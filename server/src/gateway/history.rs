//! Match history endpoints, authenticated by a session token:
//! `GET /api/me/matches` (plan match-history D5–D7, D15, D16) and
//! `GET /api/me/matches/{id}` with its duels (plan duel-detail D3).

use std::sync::Arc;

use axum::{
    extract::{rejection::QueryRejection, Path, Query, State},
    http::{HeaderMap, StatusCode},
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    gateway::auth::bearer,
    services::history::{
        detail_for, entry_for, HistoryUnavailable, MatchHistoryStore, DEFAULT_LIMIT, MAX_LIMIT,
    },
    AppState,
};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/me/matches", get(matches))
        .route("/api/me/matches/{id}", get(match_detail))
}

type Reply = (StatusCode, Json<Value>);

/// The history store and the caller's account: 503 when a store is
/// missing, then 401 for a missing or unknown token (match-history D6).
async fn caller<'a>(
    state: &'a AppState,
    headers: &HeaderMap,
) -> Result<(&'a dyn MatchHistoryStore, Uuid), Reply> {
    let (Some(history), Some(sessions)) = (&state.history, &state.sessions) else {
        return Err(error(StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE));
    };
    let session = match bearer(headers) {
        Some(token) => sessions.account_for_token(token).await,
        None => None,
    };
    match session {
        Some(session) => Ok((history.as_ref(), session.account_id)),
        None => Err(error(StatusCode::UNAUTHORIZED, "not logged in")),
    }
}

#[derive(Deserialize)]
struct LimitQuery {
    limit: Option<String>,
}

async fn matches(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    query: Result<Query<LimitQuery>, QueryRejection>,
) -> Reply {
    let (history, account) = match caller(&state, &headers).await {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    let parsed = match query {
        Ok(Query(LimitQuery { limit })) => {
            crate::gateway::parse_limit(limit.as_deref(), DEFAULT_LIMIT, MAX_LIMIT)
        }
        Err(_) => None,
    };
    let Some(limit) = parsed else {
        return error(StatusCode::BAD_REQUEST, BAD_LIMIT);
    };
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

/// One of the caller's matches with its duels (duel-detail D3): the id is
/// parsed here, after the store and token checks, and anything that is not
/// one of the caller's matches is the same 404.
async fn match_detail(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Reply {
    let (history, account) = match caller(&state, &headers).await {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    let Ok(id) = Uuid::parse_str(&id) else {
        return error(StatusCode::NOT_FOUND, NOT_FOUND);
    };
    match history.detail(account, id).await {
        Ok(Some((record, duels))) => match detail_for(account, &record, &duels) {
            Some(detail) => (StatusCode::OK, Json(json!(detail))),
            None => error(StatusCode::NOT_FOUND, NOT_FOUND),
        },
        Ok(None) => error(StatusCode::NOT_FOUND, NOT_FOUND),
        Err(HistoryUnavailable) => error(StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE),
    }
}

const NOT_FOUND: &str = "match not found";
const BAD_LIMIT: &str = "limit must be a whole number from 1";
const UNAVAILABLE: &str = "match history is unavailable";

fn error(status: StatusCode, message: &str) -> Reply {
    (status, Json(json!({ "error": message })))
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, sync::Arc};

    use axum::{body::Body, http::Request, http::StatusCode, Router};
    use chrono::{TimeZone, Utc};
    use serde_json::{json, Value};
    use shared::{
        chess::{ChessMove, Color, GameResult, Piece, PieceKind, ResultReason, Square},
        protocol::{AccountSummary, DuelEndReason, DuelRole},
    };
    use tower::ServiceExt;
    use uuid::Uuid;

    use crate::{
        services::{
            history::{
                DuelRecord, DuelistRecord, MatchHistoryStore, MatchRecord, MemoryMatchHistoryStore,
                SideRecord,
            },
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
            time_control: "3+2".into(),
        }
    }

    fn app(
        history: Option<Arc<dyn MatchHistoryStore>>,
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
            accounts: None,
            sessions,
            history,
        });
        crate::gateway::router(state, None)
    }

    fn store(records: Vec<MatchRecord>) -> Option<Arc<dyn MatchHistoryStore>> {
        Some(Arc::new(MemoryMatchHistoryStore {
            records,
            duels: Default::default(),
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
                    provisional: false,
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
            duels: Default::default(),
            failing: true,
        }));
        let broken = app(failing, sessions);
        assert_eq!(
            get(&broken, "/api/me/matches", Some(&auth)).await,
            (StatusCode::SERVICE_UNAVAILABLE, unavailable)
        );
    }

    /// Neo's white pawn takes on d5 and wins by elimination in 9.5 s.
    fn pawn_duel() -> DuelRecord {
        DuelRecord {
            mv: ChessMove {
                from: Square::new(4, 3).unwrap(),
                to: Square::new(3, 4).unwrap(),
                promotion: None,
            },
            arena: "crypt".into(),
            attacker: Piece {
                color: Color::White,
                kind: PieceKind::Pawn,
            },
            defender: PieceKind::Pawn,
            winner: DuelRole::Attacker,
            reason: DuelEndReason::Eliminated,
            duration_ms: 9_500,
            duelists: [
                DuelistRecord {
                    health: 76,
                    shots: 20,
                    hits: 13,
                },
                DuelistRecord {
                    health: 0,
                    shots: 11,
                    hits: 3,
                },
            ],
        }
    }

    /// Match 1 has two duels, match 2 none; match 3 is between strangers.
    fn detail_app(sessions: Option<Arc<dyn SessionStore>>) -> Router {
        let mut strangers = record(3, 40, None);
        strangers.white.account = Some(Uuid::from_u128(50));
        strangers.black.account = Some(Uuid::from_u128(51));
        let mut timeout = pawn_duel();
        timeout.reason = DuelEndReason::Timeout;
        timeout.winner = DuelRole::Defender;
        let store = MemoryMatchHistoryStore {
            records: vec![
                record(1, 5, Some(Color::White)),
                record(2, 10, None),
                strangers,
            ],
            duels: HashMap::from([
                (Uuid::from_u128(1), vec![pawn_duel(), timeout]),
                (Uuid::from_u128(3), vec![pawn_duel()]),
            ]),
            failing: false,
        };
        app(Some(Arc::new(store)), sessions)
    }

    #[tokio::test]
    async fn a_match_comes_with_its_duels_in_order_from_the_callers_side() {
        let (sessions, token) = logged_in(TRINITY).await;
        let app = detail_app(sessions);
        let (status, body) = get(
            &app,
            &format!("/api/me/matches/{}", id(1)),
            Some(&format!("Bearer {token}")),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            (body["id"].clone(), body["color"].clone()),
            (json!(id(1)), json!("black"))
        );
        assert_eq!(body["result"], "loss");
        assert_eq!(body["time_control"], "3+2");
        let duels = body["duels"].as_array().unwrap();
        assert_eq!(duels.len(), 2);
        assert_eq!(
            duels[0],
            json!({
                "order": 1,
                "move": {"from": {"file": 4, "rank": 3}, "to": {"file": 3, "rank": 4}, "promotion": null},
                "arena": "crypt",
                "role": "defender",
                "won": false,
                "reason": "eliminated",
                "duration_ms": 9500,
                "you": {"piece": "pawn", "health": 0, "shots": 11, "hits": 3, "damage": 24},
                "opponent": {"piece": "pawn", "health": 76, "shots": 20, "hits": 13, "damage": 100},
            })
        );
        assert_eq!(
            (duels[1]["order"].clone(), duels[1]["won"].clone()),
            (json!(2), json!(true))
        );
        assert_eq!(duels[1]["reason"], "timeout");
    }

    #[tokio::test]
    async fn a_match_recorded_without_duels_has_an_empty_list() {
        let (sessions, token) = logged_in(NEO).await;
        let app = detail_app(sessions);
        let path = format!("/api/me/matches/{}", id(2));
        let (status, body) = get(&app, &path, Some(&format!("Bearer {token}"))).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["duels"], json!([]));
        assert_eq!(body["result"], "draw");
    }

    #[tokio::test]
    async fn someone_elses_an_unknown_or_a_malformed_match_id_is_a_404() {
        let (sessions, token) = logged_in(NEO).await;
        let app = detail_app(sessions);
        let auth = format!("Bearer {token}");
        for path in [id(3), id(99), "not-a-uuid".into()] {
            let (status, body) = get(&app, &format!("/api/me/matches/{path}"), Some(&auth)).await;
            assert_eq!(
                (status, body),
                (StatusCode::NOT_FOUND, json!({"error": "match not found"})),
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn the_detail_answers_401_and_503_like_the_list() {
        let unavailable = json!({"error": "match history is unavailable"});
        let (sessions, token) = logged_in(NEO).await;
        let auth = format!("Bearer {token}");
        let path = format!("/api/me/matches/{}", id(1));
        let app_ok = detail_app(sessions.clone());
        for authorization in [None, Some("Bearer nope")] {
            assert_eq!(
                get(&app_ok, &path, authorization).await,
                (StatusCode::UNAUTHORIZED, json!({"error": "not logged in"}))
            );
        }
        // A malformed id with no token is still a 401: the id is parsed last.
        assert_eq!(
            get(&app_ok, "/api/me/matches/zzz", None).await.0,
            StatusCode::UNAUTHORIZED
        );
        let no_history = app(None, sessions.clone());
        assert_eq!(
            get(&no_history, &path, Some(&auth)).await,
            (StatusCode::SERVICE_UNAVAILABLE, unavailable.clone())
        );
        let no_sessions = detail_app(None);
        assert_eq!(
            get(&no_sessions, &path, Some(&auth)).await,
            (StatusCode::SERVICE_UNAVAILABLE, unavailable.clone())
        );
        let failing: Option<Arc<dyn MatchHistoryStore>> = Some(Arc::new(MemoryMatchHistoryStore {
            records: vec![record(1, 5, None)],
            duels: Default::default(),
            failing: true,
        }));
        assert_eq!(
            get(&app(failing, sessions), &path, Some(&auth)).await,
            (StatusCode::SERVICE_UNAVAILABLE, unavailable)
        );
    }
}
