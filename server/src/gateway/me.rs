//! `GET /api/me` (plan player-hub D4): the caller's own **Profile page**
//! data, fresh from PostgreSQL, authenticated by a session token.

use std::sync::Arc;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::get,
    Json, Router,
};
use serde_json::{json, Value};

use crate::{gateway::auth::bearer, services::accounts::ProfileUnavailable, AppState};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/me", get(me))
}

const UNAVAILABLE: &str = "profile is unavailable";

/// Stores first (503), then the token (401), then the read (D4).
async fn me(State(state): State<Arc<AppState>>, headers: HeaderMap) -> (StatusCode, Json<Value>) {
    let (Some(accounts), Some(sessions)) = (&state.accounts, &state.sessions) else {
        return error(StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE);
    };
    let session = match bearer(&headers) {
        Some(token) => sessions.account_for_token(token).await,
        None => None,
    };
    let Some(session) = session else {
        return error(StatusCode::UNAUTHORIZED, "not logged in");
    };
    match accounts.profile(session.account_id).await {
        Ok(Some(profile)) => (StatusCode::OK, Json(json!(profile))),
        // The token outlived its account.
        Ok(None) => error(StatusCode::UNAUTHORIZED, "not logged in"),
        Err(ProfileUnavailable) => error(StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE),
    }
}

fn error(status: StatusCode, message: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": message })))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::{body::Body, http::Request, http::StatusCode, Router};
    use chrono::{TimeZone, Utc};
    use serde_json::{json, Value};
    use shared::protocol::AccountSummary;
    use tower::ServiceExt;
    use uuid::Uuid;

    use crate::{
        services::{
            accounts::{AccountStore, FailingAccountStore, MemoryAccountStore},
            matchmaking::Matchmaker,
            session_tokens::{MemorySessionStore, SessionPayload, SessionStore},
        },
        storage::Storage,
        AppState,
    };

    fn app(
        accounts: Option<Arc<dyn AccountStore>>,
        sessions: Option<Arc<dyn SessionStore>>,
    ) -> Router {
        let state = Arc::new(AppState {
            socket_limits: Default::default(),
            shutdown: Default::default(),
            metrics: crate::metrics::Metrics::default(),
            trusted_proxies: Vec::new(),
            report_limit: Default::default(),
            throttle: None,
            matchmaker: Matchmaker::new(Storage::none()),
            storage: Storage::none(),
            accounts,
            sessions,
            history: None,
        });
        crate::gateway::router(state, None)
    }

    /// A session store with one token for `account`.
    async fn token_for(sessions: &MemorySessionStore, account: Uuid) -> String {
        sessions
            .create(&SessionPayload {
                account_id: account,
                username: "neo".into(),
                summary: AccountSummary {
                    username: "neo".into(),
                    matches_played: 0,
                    matches_won: 0,
                    rating: 1200,
                    provisional: false,
                },
            })
            .await
            .unwrap()
    }

    async fn get(app: &Router, authorization: Option<&str>) -> (StatusCode, Value) {
        let mut request = Request::builder().method("GET").uri("/api/me");
        if let Some(value) = authorization {
            request = request.header("authorization", value);
        }
        let response = app
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// Neo, signed up on 21 Nov 2026 at 10:00 UTC, 12 won and 2 drawn of 19.
    async fn neo() -> (Arc<MemoryAccountStore>, Uuid) {
        let accounts = Arc::new(MemoryAccountStore::new());
        let (account, _) = accounts.create("Neo", "hunter2hunter2").await.unwrap();
        accounts.set_progress("neo", 19, 12, 2, 1250);
        accounts.set_created_at("neo", Utc.with_ymd_and_hms(2026, 11, 21, 10, 0, 0).unwrap());
        (accounts, account.id)
    }

    #[tokio::test]
    async fn the_caller_gets_its_fresh_profile() {
        let (accounts, id) = neo().await;
        let sessions = MemorySessionStore::new();
        let token = token_for(&sessions, id).await;
        let app = app(Some(accounts), Some(Arc::new(sessions)));
        assert_eq!(
            get(&app, Some(&format!("Bearer {token}"))).await,
            (
                StatusCode::OK,
                json!({
                    "username": "Neo",
                    "member_since": "2026-11-21T10:00:00Z",
                    "rating": 1250,
                    "matches_played": 19,
                    "matches_won": 12,
                    "matches_drawn": 2,
                    // A memory account is provisional until its deviation is set (plan glicko-ratings D6).
                    "provisional": true,
                })
            )
        );
    }

    #[tokio::test]
    async fn no_unknown_or_orphaned_token_is_a_401() {
        let (accounts, _) = neo().await;
        let sessions = MemorySessionStore::new();
        let orphan = token_for(&sessions, Uuid::from_u128(404)).await;
        let app = app(Some(accounts), Some(Arc::new(sessions)));
        let orphan = format!("Bearer {orphan}");
        for authorization in [
            None,
            Some("Bearer nope"),
            Some("Basic xyz"),
            Some("Bearer "),
            Some(orphan.as_str()),
        ] {
            assert_eq!(
                get(&app, authorization).await,
                (StatusCode::UNAUTHORIZED, json!({"error": "not logged in"})),
                "{authorization:?}"
            );
        }
    }

    #[tokio::test]
    async fn missing_stores_or_a_failed_read_is_a_503() {
        let unavailable = (
            StatusCode::SERVICE_UNAVAILABLE,
            json!({"error": "profile is unavailable"}),
        );
        let (accounts, id) = neo().await;
        let sessions = MemorySessionStore::new();
        let token = token_for(&sessions, id).await;
        let sessions: Arc<dyn SessionStore> = Arc::new(sessions);
        let auth = format!("Bearer {token}");
        let no_accounts = app(None, Some(sessions.clone()));
        assert_eq!(get(&no_accounts, Some(&auth)).await, unavailable);
        assert_eq!(get(&no_accounts, None).await, unavailable, "stores first");
        let no_sessions = app(Some(accounts), None);
        assert_eq!(get(&no_sessions, Some(&auth)).await, unavailable);
        let failing = app(Some(Arc::new(FailingAccountStore)), Some(sessions));
        assert_eq!(get(&failing, Some(&auth)).await, unavailable);
    }
}
