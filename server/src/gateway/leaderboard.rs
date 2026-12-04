//! `GET /api/leaderboard` (plan leaderboard D5): the **Leaderboard**, public;
//! with a Bearer token also the caller's own row.

use std::sync::Arc;

use axum::{
    extract::{rejection::QueryRejection, Query, State},
    http::{HeaderMap, StatusCode},
    routing::get,
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    gateway::{auth::bearer, parse_limit},
    services::leaderboard::{rank, Ranked},
    AppState,
};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/leaderboard", get(leaderboard))
}

const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 100;

type Reply = (StatusCode, Json<Value>);

fn error(status: StatusCode, message: &str) -> Reply {
    (status, Json(json!({ "error": message })))
}

/// One row of the JSON (D5); `rank` is `None` only for a provisional `you`.
#[derive(Serialize)]
struct Row {
    rank: Option<u32>,
    username: String,
    rating: i32,
    matches_played: u32,
    matches_won: u32,
}

impl From<&Ranked> for Row {
    fn from(r: &Ranked) -> Self {
        Row {
            rank: Some(r.rank),
            username: r.username.clone(),
            rating: r.rating,
            matches_played: r.matches_played,
            matches_won: r.matches_won,
        }
    }
}

#[derive(Deserialize)]
struct LimitQuery {
    limit: Option<String>,
}

/// D5, D9: the store first (503), then the ranking, then the caller's own row.
async fn leaderboard(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    query: Result<Query<LimitQuery>, QueryRejection>,
) -> Reply {
    let Some(accounts) = &state.accounts else {
        return error(
            StatusCode::SERVICE_UNAVAILABLE,
            "leaderboard is unavailable",
        );
    };
    let limit = match query {
        Ok(Query(LimitQuery { limit })) => parse_limit(limit.as_deref(), DEFAULT_LIMIT, MAX_LIMIT),
        Err(_) => None,
    };
    let Some(limit) = limit else {
        return error(
            StatusCode::BAD_REQUEST,
            "limit must be a whole number from 1",
        );
    };
    let Ok(standings) = accounts.standings().await else {
        return error(
            StatusCode::SERVICE_UNAVAILABLE,
            "leaderboard is unavailable",
        );
    };
    let ranked = rank(standings, Utc::now());
    let you = you(&state, &headers, &ranked).await;
    let entries: Vec<Row> = ranked.iter().take(limit as usize).map(Row::from).collect();
    (
        StatusCode::OK,
        Json(json!({ "entries": entries, "you": you })),
    )
}

/// The caller's row from the one ranking, else its profile with no rank;
/// `None` for a guest, an unknown token or a gone account, never an error (D5).
async fn you(state: &AppState, headers: &HeaderMap, ranked: &[Ranked]) -> Option<Row> {
    let (accounts, sessions) = (state.accounts.as_ref()?, state.sessions.as_ref()?);
    let session = sessions.account_for_token(bearer(headers)?).await?;
    if let Some(r) = ranked.iter().find(|r| r.account_id == session.account_id) {
        return Some(Row::from(r));
    }
    let profile = accounts.profile(session.account_id).await.ok()??;
    Some(Row {
        rank: None,
        username: profile.username,
        rating: profile.rating,
        matches_played: profile.matches_played,
        matches_won: profile.matches_won,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use async_trait::async_trait;
    use axum::{body::Body, http::Request, http::StatusCode, Router};
    use serde_json::{json, Value};
    use shared::protocol::AccountSummary;
    use tower::ServiceExt;
    use uuid::Uuid;

    use crate::{
        services::{
            accounts::{
                Account, AccountProfile, AccountStore, CreateError, DeleteError,
                FailingAccountStore, LoginError, MemoryAccountStore, PasswordChangeError,
                ProfileUnavailable,
            },
            leaderboard::Standing,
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

    async fn get(app: &Router, uri: &str, token: Option<&str>) -> (StatusCode, Value) {
        let mut request = Request::builder().method("GET").uri(uri);
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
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

    /// Accounts made through the memory store; `provisional` ones via its own flag.
    struct Board {
        accounts: Arc<MemoryAccountStore>,
        sessions: Arc<MemorySessionStore>,
        ids: Vec<Uuid>,
    }

    impl Board {
        async fn new(players: &[(&str, i32, u32, u32, bool)]) -> Self {
            let accounts = Arc::new(MemoryAccountStore::new());
            let mut ids = Vec::new();
            for &(name, rating, played, won, provisional) in players {
                let (account, _) = accounts.create(name, "hunter2hunter2").await.unwrap();
                accounts.set_progress(name, played, won, 0, rating);
                accounts.set_deviation(name, if provisional { 200.0 } else { 60.0 });
                ids.push(account.id);
            }
            Board {
                accounts,
                sessions: Arc::new(MemorySessionStore::new()),
                ids,
            }
        }

        fn app(&self) -> Router {
            app(Some(self.accounts.clone()), Some(self.sessions.clone()))
        }

        async fn token(&self, i: usize) -> String {
            let summary = AccountSummary {
                username: String::new(),
                matches_played: 0,
                matches_won: 0,
                rating: 1200,
                provisional: false,
            };
            let payload = SessionPayload {
                account_id: self.ids[i],
                username: String::new(),
                summary,
            };
            self.sessions.create(&payload).await.unwrap()
        }
    }

    fn entry(rank: u32, name: &str, rating: i32, played: u32, won: u32) -> Value {
        json!({ "rank": rank, "username": name, "rating": rating, "matches_played": played, "matches_won": won })
    }

    const FOUR: [(&str, i32, u32, u32, bool); 4] = [
        ("carol", 1400, 8, 4, false),
        ("alice", 1500, 10, 7, false),
        ("dave", 1700, 2, 2, true),
        ("bob", 1300, 5, 1, false),
    ];

    /// L1: the established accounts in order, the provisional one left out.
    #[tokio::test]
    async fn l1_the_board() {
        let board = Board::new(&FOUR).await;
        assert_eq!(
            get(&board.app(), "/api/leaderboard", None).await,
            (
                StatusCode::OK,
                json!({
                    "entries": [
                        entry(1, "alice", 1500, 10, 7),
                        entry(2, "carol", 1400, 8, 4),
                        entry(3, "bob", 1300, 5, 1),
                    ],
                    "you": null,
                })
            )
        );
    }

    /// L2: the limit's default, clamp and refusals (101 established standings, no password hashing).
    #[tokio::test]
    async fn l2_limit() {
        let standings = (0..101)
            .map(|i| Standing {
                account_id: Uuid::from_u128(i),
                username: format!("p{i:03}"),
                matches_played: 1,
                matches_won: 1,
                stored: crate::services::progress::Stored {
                    rating: 1500,
                    deviation: 50.0,
                    volatility: 0.06,
                    last_rated_at: None,
                },
            })
            .collect();
        let app = app(Some(Arc::new(Fixed(standings))), None);
        let count = |v: &Value| v["entries"].as_array().unwrap().len();
        for (query, n) in [
            ("", 50),
            ("?limit=2", 2),
            ("?limit=%2B2", 2),
            ("?limit=002", 2),
            ("?limit=999", 100),
            ("?limit=99999999999999999999", 100),
        ] {
            let (status, body) = get(&app, &format!("/api/leaderboard{query}"), None).await;
            assert_eq!((status, count(&body)), (StatusCode::OK, n), "{query}");
        }
        for query in ["?limit=0", "?limit=x", "?limit=-1", "?limit=+2"] {
            assert_eq!(
                get(&app, &format!("/api/leaderboard{query}"), None).await,
                (
                    StatusCode::BAD_REQUEST,
                    json!({"error": "limit must be a whole number from 1"})
                ),
                "{query}"
            );
        }
    }

    /// L3: the caller's own row: ranked outside the limit, provisional, or none.
    #[tokio::test]
    async fn l3_you() {
        let board = Board::new(&FOUR).await;
        let app = board.app();
        let bob = board.token(3).await;
        let (_, body) = get(&app, "/api/leaderboard?limit=1", Some(&bob)).await;
        assert_eq!(body["you"], entry(3, "bob", 1300, 5, 1));
        let profile = board.accounts.profile(board.ids[3]).await.unwrap().unwrap();
        assert_eq!(
            (
                body["you"]["rating"].as_i64(),
                body["you"]["matches_played"].as_u64()
            ),
            (
                Some(i64::from(profile.rating)),
                Some(u64::from(profile.matches_played))
            )
        );
        let dave = board.token(2).await;
        let (_, body) = get(&app, "/api/leaderboard", Some(&dave)).await;
        assert_eq!(
            body["you"],
            json!({"rank": null, "username": "dave", "rating": 1700, "matches_played": 2, "matches_won": 2})
        );
        assert_eq!(
            get(&app, "/api/leaderboard", Some("nope")).await.1["you"],
            Value::Null
        );
        let no_sessions = app_without_sessions(&board);
        assert_eq!(
            get(&no_sessions, "/api/leaderboard", Some(&bob)).await,
            (StatusCode::OK, get(&app, "/api/leaderboard", None).await.1)
        );
        board
            .accounts
            .delete(board.ids[3], "hunter2hunter2")
            .await
            .unwrap();
        let (status, body) = get(&app, "/api/leaderboard", Some(&bob)).await;
        assert_eq!((status, &body["you"]), (StatusCode::OK, &Value::Null));
    }

    fn app_without_sessions(board: &Board) -> Router {
        app(Some(board.accounts.clone()), None)
    }

    /// L4: no or a failing account store → 503.
    #[tokio::test]
    async fn l4_unavailable() {
        let unavailable = (
            StatusCode::SERVICE_UNAVAILABLE,
            json!({"error": "leaderboard is unavailable"}),
        );
        assert_eq!(
            get(&app(None, None), "/api/leaderboard", None).await,
            unavailable
        );
        assert_eq!(
            get(
                &app(Some(Arc::new(FailingAccountStore)), None),
                "/api/leaderboard",
                None
            )
            .await,
            unavailable
        );
    }

    /// Only standings (L2).
    struct Fixed(Vec<Standing>);

    #[async_trait]
    impl AccountStore for Fixed {
        async fn create(&self, _: &str, _: &str) -> Result<(Account, AccountSummary), CreateError> {
            unimplemented!()
        }
        async fn verify_login(
            &self,
            _: &str,
            _: &str,
        ) -> Result<(Account, AccountSummary), LoginError> {
            unimplemented!()
        }
        async fn profile(&self, _: Uuid) -> Result<Option<AccountProfile>, ProfileUnavailable> {
            unimplemented!()
        }
        async fn change_password(
            &self,
            _: Uuid,
            _: &str,
            _: &str,
        ) -> Result<(), PasswordChangeError> {
            unimplemented!()
        }
        async fn delete(&self, _: Uuid, _: &str) -> Result<(), DeleteError> {
            unimplemented!()
        }
        async fn standings(&self) -> Result<Vec<Standing>, ProfileUnavailable> {
            Ok(self.0.clone())
        }
    }

    /// Standings work, `profile` fails (L4's note).
    struct ProfileDown(Arc<MemoryAccountStore>);

    #[async_trait]
    impl AccountStore for ProfileDown {
        async fn create(&self, u: &str, p: &str) -> Result<(Account, AccountSummary), CreateError> {
            self.0.create(u, p).await
        }
        async fn verify_login(
            &self,
            u: &str,
            p: &str,
        ) -> Result<(Account, AccountSummary), LoginError> {
            self.0.verify_login(u, p).await
        }
        async fn profile(&self, _: Uuid) -> Result<Option<AccountProfile>, ProfileUnavailable> {
            Err(ProfileUnavailable)
        }
        async fn change_password(
            &self,
            i: Uuid,
            c: &str,
            n: &str,
        ) -> Result<(), PasswordChangeError> {
            self.0.change_password(i, c, n).await
        }
        async fn delete(&self, i: Uuid, p: &str) -> Result<(), DeleteError> {
            self.0.delete(i, p).await
        }
        async fn standings(&self) -> Result<Vec<Standing>, ProfileUnavailable> {
            self.0.standings().await
        }
    }

    /// L4: a failed `profile` for `you` is no 503; a ranked caller never needs it.
    #[tokio::test]
    async fn l4_profile_read_fails() {
        let board = Board::new(&FOUR).await;
        let app = app(
            Some(Arc::new(ProfileDown(board.accounts.clone()))),
            Some(board.sessions.clone()),
        );
        let dave = board.token(2).await;
        let (status, body) = get(&app, "/api/leaderboard", Some(&dave)).await;
        assert_eq!((status, &body["you"]), (StatusCode::OK, &Value::Null));
        let alice = board.token(1).await;
        assert_eq!(
            get(&app, "/api/leaderboard", Some(&alice)).await.1["you"],
            entry(1, "alice", 1500, 10, 7)
        );
    }
}
