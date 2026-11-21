//! Match history endpoint (plan match-history D5–D7, D15, D16):
//! `GET /api/me/matches`, authenticated by a session token.

use std::{num::IntErrorKind, sync::Arc};

use axum::{
    extract::{rejection::QueryRejection, Query, State},
    http::{HeaderMap, StatusCode},
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    gateway::auth::bearer,
    services::history::{entry_for, HistoryUnavailable, DEFAULT_LIMIT, MAX_LIMIT},
    AppState,
};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/me/matches", get(matches))
}

#[derive(Deserialize)]
struct LimitQuery {
    limit: Option<String>,
}

async fn matches(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    query: Result<Query<LimitQuery>, QueryRejection>,
) -> (StatusCode, Json<Value>) {
    let (Some(history), Some(sessions)) = (&state.history, &state.sessions) else {
        return error(StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE);
    };
    let session = match bearer(&headers) {
        Some(token) => sessions.account_for_token(token).await,
        None => None,
    };
    let Some(session) = session else {
        return error(StatusCode::UNAUTHORIZED, "not logged in");
    };
    let limit = match query {
        Ok(Query(LimitQuery { limit: None })) => DEFAULT_LIMIT,
        Ok(Query(LimitQuery { limit: Some(text) })) => match text.parse::<i64>() {
            Ok(n) if n >= 1 => n.min(MAX_LIMIT),
            // Too many digits for an i64 is still "above 50" (D5).
            Err(e) if *e.kind() == IntErrorKind::PosOverflow => MAX_LIMIT,
            _ => return error(StatusCode::BAD_REQUEST, BAD_LIMIT),
        },
        Err(_) => return error(StatusCode::BAD_REQUEST, BAD_LIMIT),
    };
    let account = session.account_id;
    match history.recent(account, limit).await {
        Ok(records) => {
            let entries: Vec<_> = records
                .iter()
                .filter_map(|record| entry_for(account, record))
                .collect();
            (StatusCode::OK, Json(json!({ "matches": entries })))
        }
        Err(HistoryUnavailable) => error(StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE),
    }
}

const BAD_LIMIT: &str = "limit must be a whole number from 1";
const UNAVAILABLE: &str = "match history is unavailable";

fn error(status: StatusCode, message: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": message })))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::{body::Body, http::Request, http::StatusCode, Router};
    use chrono::{TimeZone, Utc};
    use serde_json::{json, Value};
    use shared::{
        chess::{Color, GameResult, ResultReason},
        protocol::AccountSummary,
    };
    use tower::ServiceExt;
    use uuid::Uuid;

    use crate::{
        services::{
            history::{MatchHistoryStore, MatchRecord, MemoryMatchHistoryStore, SideRecord},
            matchmaking::Matchmaker,
            session_tokens::{MemorySessionStore, SessionPayload, SessionStore},
        },
        storage::Storage,
        AppState,
    };

    const NEO: Uuid = Uuid::from_u128(1);
    const TRINITY: Uuid = Uuid::from_u128(2);

    /// Neo on white vs Trinity, ending `minute` minutes past ten, row id `id`.
    fn record(id: u128, minute: u32, winner: Option<Color>) -> MatchRecord {
        MatchRecord {
            id: Uuid::from_u128(id),
            white: SideRecord {
                account: Some(NEO),
                name: "neo".into(),
                rating_before: Some(1200),
                rating_after: Some(1216),
            },
            black: SideRecord {
                account: Some(TRINITY),
                name: "trinity".into(),
                rating_before: Some(1200),
                rating_after: Some(1184),
            },
            result: GameResult {
                winner,
                reason: ResultReason::Checkmate,
            },
            started_at: Utc.with_ymd_and_hms(2026, 11, 21, 9, 0, 0).unwrap(),
            finished_at: Utc.with_ymd_and_hms(2026, 11, 21, 10, minute, 0).unwrap(),
        }
    }

    fn app(
        history: Option<Arc<dyn MatchHistoryStore>>,
        sessions: Option<Arc<dyn SessionStore>>,
    ) -> Router {
        let state = Arc::new(AppState {
            matchmaker: Matchmaker::new(Storage::none()),
            storage: Storage::none(),
            accounts: None,
            sessions,
            history,
        });
        crate::gateway::router(state, None)
    }

    fn store(records: Vec<MatchRecord>) -> Option<Arc<dyn MatchHistoryStore>> {
        Some(Arc::new(MemoryMatchHistoryStore {
            records,
            failing: false,
        }))
    }

    /// A session store holding one token for `account`.
    async fn logged_in(account: Uuid) -> (Option<Arc<dyn SessionStore>>, String) {
        let sessions = MemorySessionStore::new();
        let token = sessions
            .create(&SessionPayload {
                account_id: account,
                username: "neo".into(),
                summary: AccountSummary {
                    username: "neo".into(),
                    matches_played: 0,
                    matches_won: 0,
                    rating: 1200,
                },
            })
            .await
            .unwrap();
        (Some(Arc::new(sessions)), token)
    }

    async fn get(app: &Router, path: &str, authorization: Option<&str>) -> (StatusCode, Value) {
        let mut request = Request::builder().method("GET").uri(path);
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

    fn ids(body: &Value) -> Vec<String> {
        body["matches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].as_str().unwrap().to_string())
            .collect()
    }

    fn id(n: u128) -> String {
        Uuid::from_u128(n).to_string()
    }

    #[tokio::test]
    async fn lists_the_callers_matches_newest_first_from_their_side() {
        let (sessions, token) = logged_in(TRINITY).await;
        let records = vec![
            record(1, 5, Some(Color::White)),
            record(2, 30, None),
            record(3, 30, Some(Color::Black)),
        ];
        let app = app(store(records), sessions);
        let (status, body) = get(&app, "/api/me/matches", Some(&format!("Bearer {token}"))).await;
        assert_eq!(status, StatusCode::OK);
        // Tie on finished_at: the higher id first.
        assert_eq!(ids(&body), vec![id(3), id(2), id(1)]);
        let newest = &body["matches"][0];
        assert_eq!(newest["color"], "black");
        assert_eq!(newest["result"], "win");
        assert_eq!(newest["opponent"], json!({"name": "neo", "account": true}));
        assert_eq!(
            (
                newest["rating_before"].clone(),
                newest["rating_after"].clone()
            ),
            (json!(1200), json!(1184))
        );
        assert_eq!(body["matches"][1]["result"], "draw");
        assert_eq!(body["matches"][2]["result"], "loss");
    }

    #[tokio::test]
    async fn an_account_with_no_matches_gets_an_empty_list() {
        let (sessions, token) = logged_in(Uuid::from_u128(42)).await;
        let app = app(store(vec![record(1, 5, None)]), sessions);
        let (status, body) = get(&app, "/api/me/matches", Some(&format!("Bearer {token}"))).await;
        assert_eq!((status, body), (StatusCode::OK, json!({"matches": []})));
    }

    #[tokio::test]
    async fn limit_defaults_to_20_and_clamps_to_50() {
        let (sessions, token) = logged_in(NEO).await;
        let records = (0..60).map(|i| record(i, (i % 60) as u32, None)).collect();
        let app = app(store(records), sessions);
        let auth = format!("Bearer {token}");
        for (query, expected) in [
            ("", 20),
            ("?limit=1", 1),
            ("?limit=007", 7),
            ("?limit=%2B2", 2),
            ("?limit=50", 50),
            ("?limit=999", 50),
            ("?limit=99999999999999999999", 50),
        ] {
            let (status, body) = get(&app, &format!("/api/me/matches{query}"), Some(&auth)).await;
            assert_eq!(status, StatusCode::OK, "{query}");
            assert_eq!(ids(&body).len(), expected, "{query}");
        }
    }

    #[tokio::test]
    async fn a_bad_limit_is_a_400_with_a_json_error() {
        let (sessions, token) = logged_in(NEO).await;
        let app = app(store(vec![]), sessions);
        let auth = format!("Bearer {token}");
        for query in ["0", "-3", "abc", "", "1&limit=2", "+2"] {
            let (status, body) =
                get(&app, &format!("/api/me/matches?limit={query}"), Some(&auth)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{query}");
            assert!(body["error"].is_string(), "{query}: {body}");
        }
    }

    #[tokio::test]
    async fn no_or_unknown_token_is_a_401() {
        let (sessions, _) = logged_in(NEO).await;
        let app = app(store(vec![]), sessions);
        for authorization in [None, Some("Bearer nope"), Some("Basic xyz")] {
            let (status, body) = get(&app, "/api/me/matches", authorization).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{authorization:?}");
            assert_eq!(body, json!({"error": "not logged in"}));
        }
    }

    #[tokio::test]
    async fn missing_stores_or_a_failed_read_is_a_503() {
        let unavailable = json!({"error": "match history is unavailable"});
        let (sessions, token) = logged_in(NEO).await;
        let auth = format!("Bearer {token}");
        let no_history = app(None, sessions.clone());
        assert_eq!(
            get(&no_history, "/api/me/matches", None).await,
            (StatusCode::SERVICE_UNAVAILABLE, unavailable.clone())
        );
        let no_sessions = app(store(vec![]), None);
        assert_eq!(
            get(&no_sessions, "/api/me/matches", Some(&auth)).await,
            (StatusCode::SERVICE_UNAVAILABLE, unavailable.clone())
        );
        let failing: Option<Arc<dyn MatchHistoryStore>> = Some(Arc::new(MemoryMatchHistoryStore {
            records: vec![],
            failing: true,
        }));
        let broken = app(failing, sessions);
        assert_eq!(
            get(&broken, "/api/me/matches", Some(&auth)).await,
            (StatusCode::SERVICE_UNAVAILABLE, unavailable)
        );
    }
}
