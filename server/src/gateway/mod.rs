//! Gateway: HTTP routes and WebSocket upgrade (axum). Owns no game state;
//! hands each socket to a session task.

use std::{net::SocketAddr, path::PathBuf, sync::Arc};

use axum::{
    extract::{State, WebSocketUpgrade},
    response::IntoResponse,
    routing::get,
    serve::{ListenerExt, TapIo},
    Router,
};
use tokio::net::{TcpListener, TcpStream};
use tower_http::{cors::CorsLayer, services::ServeDir, trace::TraceLayer};

use crate::AppState;

mod account;
mod auth;
mod client_errors;
mod history;
mod invites;
mod leaderboard;
pub mod limits;
mod me;
mod session;

/// `tcp` with Nagle's algorithm off on every accepted socket, so small
/// WebSocket messages (snapshots, state) leave at once instead of waiting for
/// the peer's ACK (plan tcp-nodelay D1). A socket that refuses is kept, with
/// a warning (D2). The type is named rather than `impl Listener` so `serve`
/// can hand handlers the peer address (`ConnectInfo`, plan auth-throttle D11).
pub fn listener(tcp: TcpListener) -> TapIo<TcpListener, fn(&mut TcpStream)> {
    tcp.tap_io(no_delay as fn(&mut TcpStream))
}

fn no_delay(stream: &mut TcpStream) {
    if let Err(err) = stream.set_nodelay(true) {
        tracing::warn!("failed to set TCP_NODELAY on an accepted socket: {err}");
    }
}

/// Serve `app` on `tcp` through [`listener`]: what `main` runs.
pub async fn serve(tcp: TcpListener, app: Router) -> std::io::Result<()> {
    // The peer address feeds the attempt limits (plan auth-throttle D11).
    axum::serve(
        listener(tcp),
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
}

/// A `?limit=` value (decoded): absent → `default`; a whole number ≥ 1
/// clamped to `max`, one too big for `i64` → `max`; anything else → `None`
/// (match-history D5, leaderboard D5).
pub(crate) fn parse_limit(text: Option<&str>, default: i64, max: i64) -> Option<i64> {
    let Some(text) = text else {
        return Some(default);
    };
    match text.parse::<i64>() {
        Ok(n) if n >= 1 => Some(n.min(max)),
        Err(e) if *e.kind() == std::num::IntErrorKind::PosOverflow => Some(max),
        _ => None,
    }
}

/// The server's routes. With `static_dir` (the built client, `STATIC_DIR`),
/// every other path is served from it, so one process serves the game and
/// its WebSocket on the same origin (the Docker image does this).
pub fn router(state: Arc<AppState>, static_dir: Option<PathBuf>) -> Router {
    let mut app = Router::new()
        .route("/health", get(health))
        .route("/ws", get(ws_upgrade))
        .merge(account::routes())
        .merge(auth::routes())
        .merge(client_errors::routes())
        .merge(history::routes())
        .merge(invites::routes())
        .merge(leaderboard::routes())
        .merge(me::routes());
    if let Some(dir) = static_dir {
        app = app.fallback_service(ServeDir::new(dir));
    }
    app.layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// The private metrics listener's routes: `GET /metrics` only (plan
/// observability D1, ADR-0016).
pub fn metrics_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/metrics", get(metrics))
        .with_state(state)
}

async fn metrics(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    for (tc, seats) in state.matchmaker.queue_lengths() {
        state.metrics.set_queue_length(tc, seats);
    }
    (
        [(
            axum::http::header::CONTENT_TYPE,
            "application/openmetrics-text; version=1.0.0; charset=utf-8",
        )],
        state.metrics.encode(),
    )
}

async fn health() -> &'static str {
    "ok"
}

async fn ws_upgrade(ws: WebSocketUpgrade, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    // Plan socket-limits D1: small messages only.
    let max = state.socket_limits.max_message;
    ws.max_message_size(max)
        .max_frame_size(max)
        .on_upgrade(move |socket| session::run(socket, state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{services::matchmaking::Matchmaker, storage::Storage};
    use futures_util::{SinkExt, StreamExt};
    use serde_json::{json, Value};
    use tokio::time::{timeout, Duration};
    use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

    type Client = WebSocketStream<MaybeTlsStream<TcpStream>>;

    // ---- metrics (plan observability L1, L2, L4) ---------------------------

    fn bare_state(metrics: crate::metrics::Metrics) -> Arc<AppState> {
        Arc::new(AppState {
            socket_limits: Default::default(),
            shutdown: Default::default(),
            metrics,
            trusted_proxies: Vec::new(),
            report_limit: Default::default(),
            throttle: None,
            matchmaker: Matchmaker::new(Storage::none()),
            storage: Storage::none(),
            accounts: None,
            sessions: None,
            history: None,
        })
    }

    async fn get(app: Router, path: &str) -> (axum::http::StatusCode, String, String) {
        use tower::ServiceExt;
        let res = app
            .oneshot(
                axum::http::Request::get(path)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = res.status();
        let kind = res
            .headers()
            .get("content-type")
            .map(|v| v.to_str().unwrap().to_string())
            .unwrap_or_default();
        let body = axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap();
        (status, kind, String::from_utf8(body.to_vec()).unwrap())
    }

    // L1
    #[tokio::test]
    async fn the_metrics_router_serves_metrics_and_nothing_else() {
        let app = metrics_router(bare_state(crate::metrics::Metrics::new("abc")));
        let (status, kind, body) = get(app.clone(), "/metrics").await;
        assert_eq!(status, 200);
        assert!(kind.starts_with("application/openmetrics-text"), "{kind}");
        assert!(
            body.contains("fps_chess_build_info{build=\"abc\"} 1"),
            "{body}"
        );
        assert_eq!(get(app, "/other").await.0, 404);
    }

    // M3: the queue lengths are read at scrape time; a seat whose session is
    // gone is not counted.
    #[tokio::test]
    async fn the_metrics_page_shows_queue_lengths() {
        let tc = |s: &str| -> shared::time_control::TimeControl { s.parse().unwrap() };
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let mut kept = Vec::new();
        // Two accounts of the same id never pair, so these stay queued.
        for (i, name) in ["a", "b", "c"].into_iter().enumerate() {
            let (tx, rx) = tokio::sync::mpsc::channel(8);
            mm.join(
                format!("s{i}"),
                crate::services::auth::account(uuid::Uuid::from_u128(1), name.into()),
                tc("3+2"),
                tx,
            );
            kept.push(rx);
        }
        drop(kept.pop());
        let state = Arc::new(AppState {
            socket_limits: Default::default(),
            shutdown: Default::default(),
            metrics: crate::metrics::Metrics::default(),
            trusted_proxies: Vec::new(),
            report_limit: Default::default(),
            throttle: None,
            matchmaker: mm,
            storage: Storage::none(),
            accounts: None,
            sessions: None,
            history: None,
        });
        let body = get(metrics_router(state), "/metrics").await.2;
        assert!(
            body.contains("fps_chess_queue_length{time_control=\"3+2\"} 2"),
            "{body}"
        );
        assert!(
            body.contains("fps_chess_queue_length{time_control=\"10+0\"} 0"),
            "{body}"
        );
    }

    // L2
    #[tokio::test]
    async fn the_game_port_does_not_serve_metrics() {
        let app = router(bare_state(crate::metrics::Metrics::default()), None);
        assert_eq!(get(app, "/metrics").await.0, 404);
    }

    // L4
    #[tokio::test]
    async fn open_sockets_are_counted() {
        let metrics = crate::metrics::Metrics::default();
        let state = bare_state(metrics.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { super::serve(listener, router(state, None)).await.unwrap() });
        let ws = connect(&format!("ws://{addr}/ws")).await;
        let counted = async {
            while metrics.sockets() != 1 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        timeout(Duration::from_secs(2), counted)
            .await
            .expect("counted");
        drop(ws);
        let dropped = async {
            while metrics.sockets() != 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        timeout(Duration::from_secs(2), dropped)
            .await
            .expect("uncounted");
    }

    #[tokio::test]
    async fn accepted_sockets_send_without_nagle_delay() {
        // Plan tcp-nodelay N1.
        let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = tcp.local_addr().unwrap();
        let mut listener = super::listener(tcp);
        let client = tokio::spawn(TcpStream::connect(addr));
        let (io, _) = axum::serve::Listener::accept(&mut listener).await;
        assert!(io.nodelay().unwrap());
        client.await.unwrap().unwrap();
    }

    /// Serve the real router on a free local port; returns the WebSocket URL.
    async fn serve() -> String {
        serve_with(None).await
    }

    /// `serve` with a session store (plan accounts W1).
    async fn serve_with(
        sessions: Option<Arc<dyn crate::services::session_tokens::SessionStore>>,
    ) -> String {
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
            history: None,
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { super::serve(listener, router(state, None)).await.unwrap() });
        format!("ws://{addr}/ws")
    }

    /// GET `path` over a raw HTTP/1.1 connection; returns the whole response.
    async fn http_get(addr: std::net::SocketAddr, path: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut tcp = TcpStream::connect(addr).await.unwrap();
        let req = format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
        tcp.write_all(req.as_bytes()).await.unwrap();
        let mut out = String::new();
        tcp.read_to_string(&mut out).await.unwrap();
        out
    }

    /// POST a JSON login over a raw HTTP/1.1 connection; the status line.
    async fn http_login(addr: std::net::SocketAddr, username: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let body = json!({"username": username, "password": "hunter2wrong"}).to_string();
        let mut tcp = TcpStream::connect(addr).await.unwrap();
        let req = format!(
            "POST /api/auth/login HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        tcp.write_all(req.as_bytes()).await.unwrap();
        let mut out = String::new();
        tcp.read_to_string(&mut out).await.unwrap();
        out.lines().next().unwrap_or_default().to_string()
    }

    /// The served app hands handlers the peer address, so the per-IP
    /// attempt limit works for real (plan auth-throttle S1).
    #[tokio::test]
    async fn the_served_app_limits_logins_per_peer() {
        use crate::services::throttle::{MemoryAttemptStore, Throttle};
        let state = Arc::new(AppState {
            socket_limits: Default::default(),
            shutdown: Default::default(),
            metrics: crate::metrics::Metrics::default(),
            trusted_proxies: Vec::new(),
            report_limit: Default::default(),
            throttle: Some(Throttle::new(
                Arc::new(MemoryAttemptStore::new()),
                Vec::new(),
            )),
            matchmaker: Matchmaker::new(Storage::none()),
            storage: Storage::none(),
            accounts: Some(Arc::new(
                crate::services::accounts::MemoryAccountStore::new(),
            )),
            sessions: Some(Arc::new(
                crate::services::session_tokens::MemorySessionStore::new(),
            )),
            history: None,
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { super::serve(listener, router(state, None)).await.unwrap() });
        for i in 0..30 {
            let status = http_login(addr, &format!("user{i}")).await;
            assert!(status.starts_with("HTTP/1.1 401"), "{i}: {status}");
        }
        let status = http_login(addr, "another").await;
        assert!(status.starts_with("HTTP/1.1 429"), "{status}");
    }

    #[tokio::test]
    async fn serves_the_built_client_from_the_static_dir() {
        let dir = std::env::temp_dir().join(format!("fps_chess_static_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        std::fs::write(dir.join("index.html"), "<title>FPS Chess</title>").unwrap();
        std::fs::write(dir.join("assets/app.js"), "console.log(1)").unwrap();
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
            sessions: None,
            history: None,
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = router(state, Some(dir.clone()));
        tokio::spawn(async move { super::serve(listener, app).await.unwrap() });

        let index = http_get(addr, "/").await;
        assert!(index.starts_with("HTTP/1.1 200"), "{index}");
        assert!(index.contains("<title>FPS Chess</title>"));
        assert!(http_get(addr, "/assets/app.js")
            .await
            .contains("console.log(1)"));
        assert!(http_get(addr, "/health").await.ends_with("ok"));
        assert!(http_get(addr, "/missing.js")
            .await
            .starts_with("HTTP/1.1 404"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    async fn connect(url: &str) -> Client {
        connect_async(url).await.expect("connect").0
    }

    async fn send(ws: &mut Client, msg: Value) {
        ws.send(Message::Text(msg.to_string().into()))
            .await
            .unwrap();
    }

    /// Next message of type `ty`, skipping snapshots (and match states unless
    /// `ty` is one). Any other type fails the test. Fails after 2 s.
    async fn next_of(ws: &mut Client, ty: &str) -> Value {
        timeout(Duration::from_secs(2), async {
            loop {
                let msg = ws
                    .next()
                    .await
                    .expect("socket closed")
                    .expect("socket error");
                let Message::Text(text) = msg else { continue };
                let v: Value = serde_json::from_str(text.as_str()).unwrap();
                if v["type"] == "snapshot" || (v["type"] == "match_state" && ty != "match_state") {
                    continue;
                }
                assert_eq!(v["type"], ty, "unexpected message {v}");
                return v;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {ty}"))
    }

    /// An in-memory session store holding one token for account "neo".
    async fn store_with_neo() -> (
        Arc<dyn crate::services::session_tokens::SessionStore>,
        String,
    ) {
        use crate::services::session_tokens::{MemorySessionStore, SessionPayload, SessionStore};
        let store = MemorySessionStore::new();
        let token = store
            .create(&SessionPayload {
                account_id: uuid::Uuid::from_u128(7),
                username: "neo".into(),
                summary: shared::protocol::AccountSummary {
                    username: "neo".into(),
                    matches_played: 3,
                    matches_won: 2,
                    rating: 1216,
                    provisional: false,
                },
            })
            .await
            .unwrap();
        (Arc::new(store), token)
    }

    #[tokio::test]
    async fn a_valid_session_token_joins_as_its_account() {
        let (store, token) = store_with_neo().await;
        let url = serve_with(Some(store)).await;
        let mut a = connect(&url).await;
        send(&mut a, json!({"type": "join", "name": "", "token": token})).await;
        let welcome = next_of(&mut a, "welcome").await;
        assert_eq!(
            welcome["account"],
            json!({"username": "neo", "matches_played": 3, "matches_won": 2, "rating": 1216, "provisional": false})
        );

        // Paired opponents see the account's username as its display name.
        let mut b = connect(&url).await;
        send(&mut b, json!({"type": "join", "name": "bob"})).await;
        next_of(&mut b, "welcome").await;
        assert_eq!(
            next_of(&mut b, "match_started").await["opponent_name"],
            "neo"
        );
    }

    #[tokio::test]
    async fn an_unknown_token_fails_auth_and_never_queues() {
        let (store, _) = store_with_neo().await;
        let url = serve_with(Some(store)).await;
        let mut a = connect(&url).await;
        send(
            &mut a,
            json!({"type": "join", "name": "x", "token": "nope"}),
        )
        .await;
        next_of(&mut a, "auth_failed").await;

        // Still idle: a guest join on the same socket works and is not "already joined".
        send(&mut a, json!({"type": "join", "name": "alice"})).await;
        assert_eq!(next_of(&mut a, "welcome").await["account"], Value::Null);
    }

    #[tokio::test]
    async fn a_token_without_a_session_store_fails_auth() {
        let url = serve().await;
        let mut a = connect(&url).await;
        send(
            &mut a,
            json!({"type": "join", "name": "x", "token": "anything"}),
        )
        .await;
        next_of(&mut a, "auth_failed").await;
    }

    #[tokio::test]
    async fn a_join_without_a_token_is_a_guest() {
        let (store, _) = store_with_neo().await;
        let url = serve_with(Some(store)).await;
        let mut a = connect(&url).await;
        send(&mut a, json!({"type": "join", "name": "alice"})).await;
        assert_eq!(next_of(&mut a, "welcome").await["account"], Value::Null);
    }

    #[tokio::test]
    async fn two_clients_who_join_are_paired_on_opposite_sides() {
        let url = serve().await;
        let mut a = connect(&url).await;
        let mut b = connect(&url).await;

        send(&mut a, json!({"type": "join", "name": "alice"})).await;
        let welcome = next_of(&mut a, "welcome").await;
        assert!(welcome.get("entity_id").is_none());
        send(&mut b, json!({"type": "join", "name": "bob"})).await;
        next_of(&mut b, "welcome").await;

        let started_a = next_of(&mut a, "match_started").await;
        let started_b = next_of(&mut b, "match_started").await;
        assert_eq!(started_a["match_id"], started_b["match_id"]);
        assert_ne!(started_a["side"], started_b["side"]);
        assert_eq!(started_a["opponent_name"], "bob");
        assert_eq!(started_b["opponent_name"], "alice");
    }

    /// Plan time-controls D8: an unknown control is an error and leaves the
    /// session free to join again; a picked control reaches the match.
    #[tokio::test]
    async fn an_unknown_time_control_is_refused_and_a_valid_one_is_played() {
        let url = serve().await;
        let mut a = connect(&url).await;
        let mut b = connect(&url).await;

        send(
            &mut a,
            json!({"type": "join", "name": "alice", "time_control": "4+0"}),
        )
        .await;
        let err = next_of(&mut a, "error").await;
        assert!(err["message"].as_str().unwrap().contains("4+0"), "{err}");

        send(
            &mut a,
            json!({"type": "join", "name": "alice", "time_control": "3+2"}),
        )
        .await;
        next_of(&mut a, "welcome").await;
        send(
            &mut b,
            json!({"type": "join", "name": "bob", "time_control": "3+2"}),
        )
        .await;
        next_of(&mut b, "welcome").await;
        assert_eq!(
            next_of(&mut a, "match_started").await["time_control"],
            "3+2"
        );
        assert_eq!(
            next_of(&mut b, "match_started").await["time_control"],
            "3+2"
        );
    }

    /// Join both clients and wait until they are paired.
    async fn paired_pair(url: &str) -> (Client, Client) {
        let mut a = connect(url).await;
        let mut b = connect(url).await;
        send(&mut a, json!({"type": "join", "name": "alice"})).await;
        next_of(&mut a, "welcome").await;
        send(&mut b, json!({"type": "join", "name": "bob"})).await;
        next_of(&mut b, "welcome").await;
        next_of(&mut a, "match_started").await;
        next_of(&mut b, "match_started").await;
        (a, b)
    }

    #[tokio::test]
    async fn when_one_client_disconnects_the_other_sees_it_away() {
        let url = serve().await;
        let (a, mut b) = paired_pair(&url).await;

        next_of(&mut b, "match_state").await;
        drop(a);
        // The seat is kept for the Away budget (plan reconnect D1).
        let state = next_of(&mut b, "match_state").await;
        assert!(state["opponent_away_ms"].as_u64().unwrap() > 0);
    }

    async fn resign(ws: &mut Client) {
        send(ws, json!({"type": "resign"})).await;
    }

    /// `match_ended`, then `rematch_available` (plan rematch D6).
    async fn game_over(ws: &mut Client) -> Value {
        let ended = next_of(ws, "match_ended").await;
        next_of(ws, "rematch_available").await;
        ended
    }

    /// Play again from the game over screen: the pairing closes, then the
    /// usual welcome (plan rematch D8).
    async fn play_again(ws: &mut Client, name: &str) {
        send(ws, json!({"type": "join", "name": name})).await;
        next_of(ws, "rematch_closed").await;
        next_of(ws, "welcome").await;
    }

    #[tokio::test]
    async fn after_match_ended_only_rematch_notices_arrive() {
        let url = serve().await;
        let (mut a, mut b) = paired_pair(&url).await;

        resign(&mut a).await;
        game_over(&mut b).await;
        let later = timeout(Duration::from_millis(300), b.next()).await;
        assert!(
            later.is_err(),
            "unexpected message after rematch_available: {later:?}"
        );
    }

    // G1
    #[tokio::test]
    async fn after_a_match_ends_the_client_can_join_again() {
        let url = serve().await;
        let (mut a, mut b) = paired_pair(&url).await;

        resign(&mut a).await;
        game_over(&mut a).await;
        game_over(&mut b).await;
        play_again(&mut b, "bob").await;
        next_of(&mut a, "rematch_closed").await;
    }

    #[tokio::test]
    async fn joining_twice_is_rejected() {
        let url = serve().await;
        let mut a = connect(&url).await;
        send(&mut a, json!({"type": "join", "name": "alice"})).await;
        next_of(&mut a, "welcome").await;

        send(&mut a, json!({"type": "join", "name": "alice"})).await;
        let error = next_of(&mut a, "error").await;
        assert_eq!(error["message"], "already joined");
    }

    #[tokio::test]
    async fn a_rejoined_client_gets_a_new_match_and_nothing_from_the_old_one() {
        let url = serve().await;
        let (mut a, mut b) = paired_pair(&url).await;
        resign(&mut a).await;
        let old = game_over(&mut b).await;
        assert_eq!(old["result"]["reason"], "resignation");

        play_again(&mut b, "bob").await;
        let mut c = connect(&url).await;
        send(&mut c, json!({"type": "join", "name": "carol"})).await;
        next_of(&mut c, "welcome").await;

        let started_b = next_of(&mut b, "match_started").await;
        let started_c = next_of(&mut c, "match_started").await;
        assert_eq!(started_b["match_id"], started_c["match_id"]);
        assert_eq!(started_b["opponent_name"], "carol");
        // The old opponent is not paired, only told rematch closed.
        game_over(&mut a).await;
        next_of(&mut a, "rematch_closed").await;
        let later = timeout(Duration::from_millis(300), a.next()).await;
        assert!(later.is_err(), "unexpected message: {later:?}");
    }

    #[tokio::test]
    async fn a_client_that_disconnects_while_queued_is_not_paired() {
        let url = serve().await;
        let mut a = connect(&url).await;
        send(&mut a, json!({"type": "join", "name": "alice"})).await;
        next_of(&mut a, "welcome").await;
        drop(a);
        // Let the server notice the closed socket before others queue.
        tokio::time::sleep(Duration::from_millis(100)).await;

        let mut b = connect(&url).await;
        send(&mut b, json!({"type": "join", "name": "bob"})).await;
        next_of(&mut b, "welcome").await;
        let mut c = connect(&url).await;
        send(&mut c, json!({"type": "join", "name": "carol"})).await;
        next_of(&mut c, "welcome").await;

        let started_b = next_of(&mut b, "match_started").await;
        assert_eq!(started_b["opponent_name"], "carol");
    }

    #[tokio::test]
    async fn inputs_before_a_match_get_no_reply() {
        let url = serve().await;
        let mut a = connect(&url).await;
        let input = json!({"type": "input", "seq": 1, "move_x": 0, "move_z": 1,
                           "yaw": 0, "pitch": 0, "fire": false});
        send(&mut a, input.clone()).await;
        send(&mut a, json!({"type": "join", "name": "alice"})).await;
        next_of(&mut a, "welcome").await;
        send(&mut a, input).await;

        let reply = timeout(Duration::from_millis(300), a.next()).await;
        assert!(
            reply.is_err(),
            "unexpected reply to an input while queued: {reply:?}"
        );
    }

    #[tokio::test]
    async fn a_move_sent_over_the_socket_reaches_both_players() {
        let url = serve().await;
        let (mut a, mut b) = paired_pair(&url).await;
        // Who is white? The one whose match_state lists legal moves.
        let sa = next_of(&mut a, "match_state").await;
        next_of(&mut b, "match_state").await;
        let (white, black) = if sa["legal_moves"].as_array().unwrap().is_empty() {
            (&mut b, &mut a)
        } else {
            (&mut a, &mut b)
        };
        let e2e4 = json!({"from": {"file": 4, "rank": 1}, "to": {"file": 4, "rank": 3}, "promotion": null});
        send(white, json!({"type": "propose_move", "move": e2e4})).await;
        assert_eq!(next_of(white, "match_state").await["side_to_move"], "black");
        assert_eq!(next_of(black, "match_state").await["side_to_move"], "black");
    }

    #[tokio::test]
    async fn a_move_before_any_match_gets_no_reply() {
        let url = serve().await;
        let mut a = connect(&url).await;
        let e2e4 = json!({"from": {"file": 4, "rank": 1}, "to": {"file": 4, "rank": 3}, "promotion": null});
        send(&mut a, json!({"type": "propose_move", "move": e2e4})).await;
        let reply = timeout(Duration::from_millis(300), a.next()).await;
        assert!(reply.is_err(), "unexpected reply: {reply:?}");
    }

    #[tokio::test]
    async fn resigning_ends_the_match_and_the_client_can_join_again() {
        let url = serve().await;
        let (mut a, mut b) = paired_pair(&url).await;
        send(&mut a, json!({"type": "resign"})).await;
        assert_eq!(game_over(&mut a).await["result"]["reason"], "resignation");
        assert_eq!(game_over(&mut b).await["result"]["reason"], "resignation");
        play_again(&mut a, "alice").await;
    }

    /// Paired clients as (white, black) with their rejoin tokens, after
    /// reading each one's first `match_state`.
    async fn sides(url: &str) -> ((Client, String), (Client, String)) {
        let mut a = connect(url).await;
        let mut b = connect(url).await;
        send(&mut a, json!({"type": "join", "name": "alice"})).await;
        next_of(&mut a, "welcome").await;
        send(&mut b, json!({"type": "join", "name": "bob"})).await;
        next_of(&mut b, "welcome").await;
        let started_a = next_of(&mut a, "match_started").await;
        let started_b = next_of(&mut b, "match_started").await;
        let token = |v: &Value| v["rejoin_token"].as_str().unwrap().to_string();
        let (ta, tb) = (token(&started_a), token(&started_b));
        next_of(&mut b, "match_state").await;
        if started_a["side"] == "white" {
            next_of(&mut a, "match_state").await;
            ((a, ta), (b, tb))
        } else {
            next_of(&mut a, "match_state").await;
            ((b, tb), (a, ta))
        }
    }

    fn uci(m: &str) -> Value {
        let b = m.as_bytes();
        json!({"from": {"file": b[0] - b'a', "rank": b[1] - b'1'},
               "to": {"file": b[2] - b'a', "rank": b[3] - b'1'}, "promotion": null})
    }

    /// Plays `e2e4 d7d5 e4d5`: both clients end up in a duel.
    async fn into_duel(white: &mut Client, black: &mut Client) {
        for (i, m) in ["e2e4", "d7d5", "e4d5"].iter().enumerate() {
            let mover = if i % 2 == 0 { &mut *white } else { &mut *black };
            send(mover, json!({"type": "propose_move", "move": uci(m)})).await;
            next_of(white, "match_state").await;
            next_of(black, "match_state").await;
        }
    }

    #[tokio::test]
    async fn match_started_carries_a_rejoin_token() {
        let url = serve().await;
        let ((_, tw), (_, tb)) = sides(&url).await;
        assert!(!tw.is_empty());
        assert_ne!(tw, tb);
    }

    #[tokio::test]
    async fn a_rejoin_with_an_unknown_token_is_rejected_and_the_client_can_join() {
        let url = serve().await;
        let mut a = connect(&url).await;
        send(&mut a, json!({"type": "rejoin", "token": "nope"})).await;
        next_of(&mut a, "rejoin_rejected").await;
        send(&mut a, json!({"type": "join", "name": "alice"})).await;
        next_of(&mut a, "welcome").await;
    }

    #[tokio::test]
    async fn rejoining_after_joining_is_rejected() {
        let url = serve().await;
        let mut a = connect(&url).await;
        send(&mut a, json!({"type": "join", "name": "alice"})).await;
        next_of(&mut a, "welcome").await;
        send(&mut a, json!({"type": "rejoin", "token": "t"})).await;
        assert_eq!(next_of(&mut a, "error").await["message"], "already joined");
    }

    #[tokio::test]
    async fn a_duelist_who_drops_can_rejoin_on_a_new_socket() {
        let url = serve().await;
        let ((mut white, token), (mut black, _)) = sides(&url).await;
        into_duel(&mut white, &mut black).await;
        drop(white);
        let paused = next_of(&mut black, "match_state").await;
        assert_eq!(paused["phase"]["waiting_for"], "white");

        let mut again = connect(&url).await;
        send(&mut again, json!({"type": "rejoin", "token": token})).await;
        let started = next_of(&mut again, "match_started").await;
        assert_eq!(started["side"], "white");
        assert_eq!(started["rejoin_token"], token.as_str());
        let state = next_of(&mut again, "match_state").await;
        assert_eq!(state["phase"]["type"], "duel");
        assert_eq!(state["phase"]["waiting_for"], Value::Null);
        let resumed = next_of(&mut black, "match_state").await;
        assert_eq!(resumed["phase"]["waiting_for"], Value::Null);
    }

    #[tokio::test]
    async fn a_rejoin_elsewhere_detaches_the_old_socket() {
        let url = serve().await;
        let ((mut white, token), (mut black, _)) = sides(&url).await;
        into_duel(&mut white, &mut black).await;

        let mut again = connect(&url).await;
        send(&mut again, json!({"type": "rejoin", "token": token})).await;
        next_of(&mut again, "match_started").await;
        let err = next_of(&mut white, "error").await;
        assert_eq!(err["message"], "rejoined elsewhere");
        let later = timeout(Duration::from_millis(300), white.next()).await;
        assert!(
            later.is_err(),
            "unexpected message after replacement: {later:?}"
        );
    }

    // ---- private match (plan private-match G1-G8) ---------------------------

    /// `name` hosts an invite for `tc` on a new socket: the socket and its code.
    async fn host_invite(url: &str, name: &str, tc: &str) -> (Client, String) {
        let mut ws = connect(url).await;
        send(
            &mut ws,
            json!({"type": "create_invite", "name": name, "time_control": tc}),
        )
        .await;
        next_of(&mut ws, "welcome").await;
        let code = next_of(&mut ws, "invite_created").await["code"]
            .as_str()
            .unwrap()
            .to_string();
        (ws, code)
    }

    // G1
    #[tokio::test]
    async fn a_friend_joins_the_hosts_private_match_by_its_code() {
        let url = serve().await;
        let (mut host, code) = host_invite(&url, "alice", "3+2").await;
        let mut friend = connect(&url).await;
        send(
            &mut friend,
            json!({"type": "join_invite", "name": "bob", "code": code}),
        )
        .await;
        next_of(&mut friend, "welcome").await;
        let a = next_of(&mut host, "match_started").await;
        let b = next_of(&mut friend, "match_started").await;
        assert_eq!(
            (a["time_control"].as_str(), b["time_control"].as_str()),
            (Some("3+2"), Some("3+2"))
        );
        assert_ne!(a["side"], b["side"]);
        assert_eq!(
            (a["opponent_name"].as_str(), b["opponent_name"].as_str()),
            (Some("bob"), Some("alice"))
        );
    }

    /// A `join_invite` for `code` on a new socket: its first reply.
    async fn try_invite(url: &str, name: &str, code: &str) -> (Client, Value) {
        let mut ws = connect(url).await;
        send(
            &mut ws,
            json!({"type": "join_invite", "name": name, "code": code}),
        )
        .await;
        let first = timeout(Duration::from_secs(2), async {
            loop {
                let Message::Text(text) = ws.next().await.unwrap().unwrap() else {
                    continue;
                };
                return serde_json::from_str::<Value>(text.as_str()).unwrap();
            }
        })
        .await
        .unwrap();
        (ws, first)
    }

    // G2
    #[tokio::test]
    async fn an_unknown_code_is_rejected_and_the_socket_can_still_queue() {
        let url = serve().await;
        let (mut ws, first) = try_invite(&url, "bob", "ABCD2345").await;
        assert_eq!(
            first,
            json!({"type": "invite_rejected", "reason": "unavailable"})
        );
        send(&mut ws, json!({"type": "join", "name": "bob"})).await;
        next_of(&mut ws, "welcome").await;
    }

    // G3
    #[tokio::test]
    async fn a_cancelled_invite_is_rejected() {
        let url = serve().await;
        let (mut host, code) = host_invite(&url, "alice", "3+2").await;
        send(&mut host, json!({"type": "leave_queue"})).await;
        // A `join` is welcomed only once the cancel left the session Idle.
        send(&mut host, json!({"type": "join", "name": "alice"})).await;
        next_of(&mut host, "welcome").await;
        let (_ws, first) = try_invite(&url, "bob", &code).await;
        assert_eq!(first["type"], "invite_rejected");
    }

    // G4
    #[tokio::test]
    async fn an_invite_whose_host_closed_the_socket_is_rejected() {
        let url = serve().await;
        let (host, code) = host_invite(&url, "alice", "3+2").await;
        drop(host);
        // No message tells when the server saw the close: give it a moment.
        tokio::time::sleep(Duration::from_millis(200)).await;
        let (_ws, first) = try_invite(&url, "bob", &code).await;
        assert_eq!(first["type"], "invite_rejected");
    }

    // G5
    #[tokio::test]
    async fn a_host_cannot_also_queue_or_join() {
        let url = serve().await;
        let (mut host, code) = host_invite(&url, "alice", "3+2").await;
        for msg in [
            json!({"type": "join", "name": "alice"}),
            json!({"type": "join_invite", "name": "alice", "code": code}),
            json!({"type": "create_invite", "name": "alice"}),
        ] {
            send(&mut host, msg).await;
            assert_eq!(
                next_of(&mut host, "error").await["message"],
                "already joined"
            );
        }
    }

    // G6
    #[tokio::test]
    async fn a_bad_token_creates_no_invite() {
        let (store, _token) = store_with_neo().await;
        let url = serve_with(Some(store)).await;
        let mut ws = connect(&url).await;
        send(
            &mut ws,
            json!({"type": "create_invite", "name": "", "token": "nope"}),
        )
        .await;
        next_of(&mut ws, "auth_failed").await;
        let (_friend, first) = try_invite(&url, "bob", "ABCD2345").await;
        assert_eq!(first["type"], "invite_rejected");
    }

    // G8
    #[tokio::test]
    async fn an_expired_invite_tells_the_host_who_can_host_again() {
        let state = Arc::new(AppState {
            socket_limits: Default::default(),
            shutdown: Default::default(),
            metrics: crate::metrics::Metrics::default(),
            trusted_proxies: Vec::new(),
            report_limit: Default::default(),
            throttle: None,
            matchmaker: Matchmaker::new(Storage::none())
                .with_invite_ttl(Duration::from_millis(200)),
            storage: Storage::none(),
            accounts: None,
            sessions: None,
            history: None,
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { super::serve(listener, router(state, None)).await.unwrap() });
        let url = format!("ws://{addr}/ws");
        let (mut host, code) = host_invite(&url, "alice", "3+2").await;
        next_of(&mut host, "invite_expired").await;
        let (_friend, first) = try_invite(&url, "bob", &code).await;
        assert_eq!(first["type"], "invite_rejected");
        send(
            &mut host,
            json!({"type": "create_invite", "name": "alice", "time_control": "3+2"}),
        )
        .await;
        next_of(&mut host, "welcome").await;
        next_of(&mut host, "invite_created").await;
    }

    // G7
    #[tokio::test]
    async fn the_game_over_screen_can_host_and_join_a_private_match() {
        let url = serve().await;
        let ((mut white, _), (mut black, _)) = finished_sides(&url).await;
        // Like Play again: the pairing closes first, for both.
        send(
            &mut white,
            json!({"type": "create_invite", "name": "alice", "time_control": "5+0"}),
        )
        .await;
        next_of(&mut white, "rematch_closed").await;
        next_of(&mut white, "welcome").await;
        let code = next_of(&mut white, "invite_created").await["code"]
            .as_str()
            .unwrap()
            .to_string();
        next_of(&mut black, "rematch_closed").await;
        send(
            &mut black,
            json!({"type": "join_invite", "name": "bob", "code": code}),
        )
        .await;
        next_of(&mut black, "welcome").await;
        let a = next_of(&mut white, "match_started").await;
        let b = next_of(&mut black, "match_started").await;
        assert_eq!(
            (a["time_control"].as_str(), b["time_control"].as_str()),
            (Some("5+0"), Some("5+0"))
        );
    }

    // G7: Main menu, then Create private match before the pairing closed.
    #[tokio::test]
    async fn an_invite_sent_while_leaving_the_game_over_screen_waits_for_the_close() {
        let url = serve().await;
        let ((mut white, _), (mut black, _)) = finished_sides(&url).await;
        send(&mut white, json!({"type": "leave_rematch"})).await;
        send(
            &mut white,
            json!({"type": "create_invite", "name": "alice", "time_control": "3+2"}),
        )
        .await;
        next_of(&mut white, "rematch_closed").await;
        next_of(&mut white, "welcome").await;
        next_of(&mut white, "invite_created").await;
        next_of(&mut black, "rematch_closed").await;
    }

    // ---- practice range (plan practice-range T1-T8) ------------------------

    // T1
    #[tokio::test]
    async fn a_practice_starts_with_its_duel_state_and_snapshots() {
        let url = serve().await;
        let mut ws = connect(&url).await;
        send(
            &mut ws,
            json!({"type": "start_practice", "name": "neo", "piece": "rook", "arena": "crossroads"}),
        )
        .await;
        next_of(&mut ws, "welcome").await;
        let started = next_of(&mut ws, "practice_started").await;
        assert_eq!(
            started,
            json!({"type": "practice_started", "piece": "rook", "arena": "crossroads"})
        );
        let stats = next_of(&mut ws, "practice_stats").await;
        assert_eq!(
            stats,
            json!({"type": "practice_stats", "shots": 0, "hits": 0, "last_ttk_ms": null, "best_ttk_ms": null})
        );
        let state = next_of(&mut ws, "match_state").await;
        let phase = &state["phase"];
        assert_eq!(phase["type"], "duel");
        assert_eq!(phase["attacker"], json!({"color": "white", "kind": "rook"}));
        assert_eq!(phase["defender"], json!({"color": "black", "kind": "pawn"}));
        assert_eq!(phase["arena"]["name"], "crossroads");
        assert_eq!(
            (
                phase["time_left_ms"].as_u64(),
                phase["countdown_ms"].as_u64()
            ),
            (Some(0), Some(0))
        );
        // Snapshots follow (binary frames).
        timeout(Duration::from_secs(2), async {
            loop {
                if let Message::Binary(_) = ws.next().await.unwrap().unwrap() {
                    return;
                }
            }
        })
        .await
        .expect("a snapshot");
    }

    /// Start a practice with `extra` fields on a new socket; past its opening
    /// messages. Returns the socket and the `practice_started` arena.
    async fn practicing(url: &str, extra: Value) -> (Client, String) {
        let mut ws = connect(url).await;
        let mut msg = json!({"type": "start_practice", "name": "neo", "piece": "queen"});
        for (k, v) in extra.as_object().unwrap() {
            msg[k] = v.clone();
        }
        send(&mut ws, msg).await;
        next_of(&mut ws, "welcome").await;
        let arena = next_of(&mut ws, "practice_started").await["arena"]
            .as_str()
            .unwrap()
            .to_string();
        next_of(&mut ws, "practice_stats").await;
        next_of(&mut ws, "match_state").await;
        (ws, arena)
    }

    /// The dummy's position in the next snapshot that has it.
    async fn dummy_pos(ws: &mut Client) -> [f32; 3] {
        timeout(Duration::from_secs(2), async {
            loop {
                let Message::Binary(bytes) = ws.next().await.unwrap().unwrap() else {
                    continue;
                };
                if let Ok(shared::protocol::ServerMessage::Snapshot { entities, .. }) =
                    shared::wire::decode_snapshot(&bytes)
                {
                    if let Some(e) = entities.iter().find(|e| e.id == 2) {
                        return e.pos;
                    }
                }
            }
        })
        .await
        .expect("a snapshot with the dummy")
    }

    // T2
    #[tokio::test]
    async fn a_practice_picks_a_pool_arena_and_refuses_an_unknown_one() {
        let url = serve().await;
        let (_ws, arena) = practicing(&url, json!({})).await;
        let names: Vec<String> = shared::arena::pool().into_iter().map(|a| a.name).collect();
        assert!(names.contains(&arena), "{arena} in {names:?}");
        let mut ws = connect(&url).await;
        send(
            &mut ws,
            json!({"type": "start_practice", "name": "neo", "piece": "pawn", "arena": "nowhere"}),
        )
        .await;
        assert_eq!(next_of(&mut ws, "error").await["message"], "unknown arena");
        send(&mut ws, json!({"type": "join", "name": "neo"})).await;
        next_of(&mut ws, "welcome").await;
    }

    // T3
    #[tokio::test]
    async fn practice_inputs_move_the_player_and_shots_count() {
        let url = serve().await;
        let (mut ws, _) = practicing(&url, json!({})).await;
        let mut frame = shared::protocol::InputFrame::neutral(1, 0.0, 0.0);
        frame.fire = true;
        let bytes = shared::wire::encode_input(&frame).unwrap();
        ws.send(Message::Binary(bytes.into())).await.unwrap();
        until_acked(&mut ws, 1).await;
        let stats = next_of(&mut ws, "practice_stats").await;
        assert!(stats["shots"].as_u64().unwrap() >= 1, "{stats}");
        // Movement reaches the practice: the player's entity moves.
        let first = player_pos(&mut ws).await;
        for seq in 2..40 {
            let mut walk = shared::protocol::InputFrame::neutral(seq, 0.0, 0.0);
            walk.move_z = 1.0;
            let bytes = shared::wire::encode_input(&walk).unwrap();
            ws.send(Message::Binary(bytes.into())).await.unwrap();
        }
        until_acked(&mut ws, 39).await;
        assert_ne!(player_pos(&mut ws).await, first);
    }

    /// The player's (net id 1) position in the next snapshot.
    async fn player_pos(ws: &mut Client) -> [f32; 3] {
        timeout(Duration::from_secs(2), async {
            loop {
                let Message::Binary(bytes) = ws.next().await.unwrap().unwrap() else {
                    continue;
                };
                if let Ok(shared::protocol::ServerMessage::Snapshot { entities, .. }) =
                    shared::wire::decode_snapshot(&bytes)
                {
                    if let Some(e) = entities.iter().find(|e| e.id == 1) {
                        return e.pos;
                    }
                }
            }
        })
        .await
        .expect("a snapshot with the player")
    }

    // ---- bot matches (plan bot G1, G2, G4, G5) -----------------------------

    /// A bot match for `name`: (socket, the human's match_started).
    async fn bot_match(url: &str, extra: Value) -> (Client, Value) {
        let mut ws = connect(url).await;
        let mut msg = json!({"type": "play_bot", "name": "alice", "time_control": "3+2", "difficulty": "easy"});
        for (k, v) in extra.as_object().unwrap() {
            msg[k] = v.clone();
        }
        send(&mut ws, msg).await;
        next_of(&mut ws, "welcome").await;
        let started = next_of(&mut ws, "match_started").await;
        (ws, started)
    }

    // G1: a bot match starts at once; a queued player of the same time
    // control is not paired with it.
    #[tokio::test]
    async fn play_bot_starts_a_match_against_the_bot() {
        let url = serve().await;
        let mut queued = connect(&url).await;
        send(
            &mut queued,
            json!({"type": "join", "name": "carol", "time_control": "3+2"}),
        )
        .await;
        next_of(&mut queued, "welcome").await;
        let (_ws, started) = bot_match(&url, json!({})).await;
        assert_eq!(started["opponent_bot"], "easy");
        assert_eq!(started["opponent_name"], "Bot");
        assert_eq!(started["time_control"], "3+2");
        let later = timeout(Duration::from_millis(300), queued.next()).await;
        assert!(later.is_err(), "the queued player stays queued");
    }

    // G2
    #[tokio::test]
    async fn play_bot_with_a_bad_token_fails_auth() {
        let url = serve().await;
        let mut ws = connect(&url).await;
        send(
            &mut ws,
            json!({"type": "play_bot", "name": "", "token": "nope", "difficulty": "hard"}),
        )
        .await;
        next_of(&mut ws, "auth_failed").await;
    }

    // G4: the player rejoins a bot match, still facing the bot.
    #[tokio::test]
    async fn a_bot_match_can_be_rejoined() {
        let url = serve().await;
        let (ws, started) = bot_match(&url, json!({})).await;
        let token = started["rejoin_token"].as_str().unwrap().to_string();
        drop(ws);
        tokio::time::sleep(Duration::from_millis(100)).await;
        let mut again = connect(&url).await;
        send(&mut again, json!({"type": "rejoin", "token": token})).await;
        let back = next_of(&mut again, "match_started").await;
        assert_eq!(back["opponent_bot"], "easy");
    }

    // G5: Play again from a bot match's game over starts a new bot match;
    // while waiting or playing, play_bot is "already joined" like join.
    #[tokio::test]
    async fn play_again_after_a_bot_match_starts_another() {
        let url = serve().await;
        let (mut ws, first) = bot_match(&url, json!({})).await;
        send(
            &mut ws,
            json!({"type": "play_bot", "name": "alice", "difficulty": "easy"}),
        )
        .await;
        assert_eq!(next_of(&mut ws, "error").await["message"], "already joined");
        send(&mut ws, json!({"type": "resign"})).await;
        next_of(&mut ws, "match_ended").await;
        next_of(&mut ws, "rematch_available").await;
        send(
            &mut ws,
            json!({"type": "play_bot", "name": "alice", "difficulty": "hard"}),
        )
        .await;
        next_of(&mut ws, "rematch_closed").await;
        next_of(&mut ws, "welcome").await;
        let second = next_of(&mut ws, "match_started").await;
        assert_eq!(second["opponent_bot"], "hard");
        assert_ne!(second["match_id"], first["match_id"]);
    }

    // D12: from the game over screen, like Play again.
    #[tokio::test]
    async fn the_game_over_screen_can_start_a_practice() {
        let url = serve().await;
        let ((mut white, _), (mut black, _)) = finished_sides(&url).await;
        send(
            &mut white,
            json!({"type": "start_practice", "name": "alice", "piece": "rook"}),
        )
        .await;
        next_of(&mut white, "rematch_closed").await;
        next_of(&mut white, "welcome").await;
        next_of(&mut white, "practice_started").await;
        next_of(&mut black, "rematch_closed").await;
    }

    // T4
    #[tokio::test]
    async fn the_strafe_mode_moves_the_dummy() {
        let url = serve().await;
        let (mut ws, _) = practicing(&url, json!({})).await;
        let before = dummy_pos(&mut ws).await;
        send(
            &mut ws,
            json!({"type": "set_practice_mode", "mode": "strafe"}),
        )
        .await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        let after = dummy_pos(&mut ws).await;
        assert_ne!(before, after);
    }

    // T5, T6
    #[tokio::test]
    async fn leaving_a_practice_ends_it_and_the_socket_can_queue() {
        let url = serve().await;
        let (mut ws, _) = practicing(&url, json!({})).await;
        for msg in [
            json!({"type": "join", "name": "neo"}),
            json!({"type": "start_practice", "name": "neo", "piece": "pawn"}),
        ] {
            send(&mut ws, msg).await;
            assert_eq!(next_of(&mut ws, "error").await["message"], "already joined");
        }
        send(&mut ws, json!({"type": "leave_practice"})).await;
        next_of(&mut ws, "practice_ended").await;
        send(&mut ws, json!({"type": "join", "name": "neo"})).await;
        next_of(&mut ws, "welcome").await;
    }

    // T7b
    #[tokio::test]
    async fn a_bad_token_starts_no_practice() {
        let (store, _token) = store_with_neo().await;
        let url = serve_with(Some(store)).await;
        let mut ws = connect(&url).await;
        send(
            &mut ws,
            json!({"type": "start_practice", "name": "", "token": "nope", "piece": "pawn"}),
        )
        .await;
        next_of(&mut ws, "auth_failed").await;
        send(&mut ws, json!({"type": "join", "name": "neo"})).await;
        next_of(&mut ws, "welcome").await;
    }

    // ---- rematch (plan rematch G1-G6) ---------------------------------------

    /// (white, black) with tokens after white resigned: both on the game
    /// over screen with rematch available.
    async fn finished_sides(url: &str) -> ((Client, String), (Client, String)) {
        let ((mut white, tw), (mut black, tb)) = sides(url).await;
        resign(&mut white).await;
        game_over(&mut white).await;
        game_over(&mut black).await;
        ((white, tw), (black, tb))
    }

    /// White offers, black accepts: each one's new `match_started`.
    async fn rematch(white: &mut Client, black: &mut Client) -> (Value, Value) {
        send(white, json!({"type": "offer_rematch"})).await;
        assert_eq!(next_of(white, "rematch_offered").await["by"], "white");
        assert_eq!(next_of(black, "rematch_offered").await["by"], "white");
        send(black, json!({"type": "accept_rematch"})).await;
        (
            next_of(white, "match_started").await,
            next_of(black, "match_started").await,
        )
    }

    // G1
    #[tokio::test]
    async fn play_again_queues_with_someone_new_not_the_old_opponent() {
        let url = serve().await;
        let ((mut white, _), (mut black, _)) = finished_sides(&url).await;
        play_again(&mut white, "alice").await;
        next_of(&mut black, "rematch_closed").await;
        let mut carol = connect(&url).await;
        send(&mut carol, json!({"type": "join", "name": "carol"})).await;
        next_of(&mut carol, "welcome").await;
        let started = next_of(&mut white, "match_started").await;
        assert_eq!(started["opponent_name"], "carol");
    }

    // G2
    #[tokio::test]
    async fn main_menu_closes_rematch_and_leaves_the_sender_idle() {
        let url = serve().await;
        let ((mut white, _), (mut black, _)) = finished_sides(&url).await;
        send(&mut white, json!({"type": "leave_rematch"})).await;
        next_of(&mut black, "rematch_closed").await;
        next_of(&mut white, "rematch_closed").await;
        // Not queued: a newcomer waits alone.
        let mut carol = connect(&url).await;
        send(&mut carol, json!({"type": "join", "name": "carol"})).await;
        next_of(&mut carol, "welcome").await;
        let later = timeout(Duration::from_millis(300), carol.next()).await;
        assert!(later.is_err(), "carol should still be waiting: {later:?}");
        // Idle, so a later join works and pairs.
        send(&mut white, json!({"type": "join", "name": "alice"})).await;
        next_of(&mut white, "welcome").await;
        assert_eq!(
            next_of(&mut white, "match_started").await["opponent_name"],
            "carol"
        );
    }

    // G3
    #[tokio::test]
    async fn an_accepted_rematch_swaps_sides_with_a_new_match_and_tokens() {
        let url = serve().await;
        let ((mut white, tw), (mut black, tb)) = finished_sides(&url).await;
        let (sw, sb) = rematch(&mut white, &mut black).await;
        assert_eq!(sw["side"], "black");
        assert_eq!(sb["side"], "white");
        assert_eq!(sw["match_id"], sb["match_id"]);
        assert_eq!(sw["time_control"], "10+0");
        assert_ne!(sw["rejoin_token"], tw.as_str());
        assert_ne!(sb["rejoin_token"], tb.as_str());
        // The fresh match plays and ends as usual.
        resign(&mut white).await;
        let ended = game_over(&mut black).await;
        assert_eq!(ended["result"]["winner"], "white");
        assert_eq!(ended["result"]["reason"], "resignation");
    }

    // G5
    #[tokio::test]
    async fn a_rematch_token_rejoins_its_new_match() {
        let url = serve().await;
        let ((mut white, _), (mut black, _)) = finished_sides(&url).await;
        let (sw, _) = rematch(&mut white, &mut black).await;
        drop(white);
        let away = next_of(&mut black, "match_state").await;
        let away = if away["opponent_away_ms"].is_null() {
            next_of(&mut black, "match_state").await
        } else {
            away
        };
        assert!(away["opponent_away_ms"].as_u64().unwrap() > 0);
        let mut again = connect(&url).await;
        let token = sw["rejoin_token"].as_str().unwrap();
        send(&mut again, json!({"type": "rejoin", "token": token})).await;
        let started = next_of(&mut again, "match_started").await;
        assert_eq!(started["match_id"], sw["match_id"]);
        assert_eq!(started["side"], "black");
    }

    // G5
    #[tokio::test]
    async fn an_old_token_cannot_rejoin_the_finished_match() {
        let url = serve().await;
        let ((_white, tw), (_black, _)) = finished_sides(&url).await;
        let mut again = connect(&url).await;
        send(&mut again, json!({"type": "rejoin", "token": tw})).await;
        next_of(&mut again, "rejoin_rejected").await;
    }

    // G5
    #[tokio::test]
    async fn a_game_over_disconnect_closes_rematch_for_the_other() {
        let url = serve().await;
        let ((white, _), (mut black, _)) = finished_sides(&url).await;
        drop(white);
        next_of(&mut black, "rematch_closed").await;
    }

    // G4: Play again racing the opponent's accept has two outcomes only.
    #[tokio::test]
    async fn play_again_racing_an_accept_either_queues_or_rematches() {
        let url = serve().await;
        let ((mut white, _), (mut black, _)) = finished_sides(&url).await;
        send(&mut white, json!({"type": "offer_rematch"})).await;
        next_of(&mut white, "rematch_offered").await;
        next_of(&mut black, "rematch_offered").await;
        send(&mut black, json!({"type": "accept_rematch"})).await;
        send(&mut white, json!({"type": "join", "name": "alice"})).await;
        let first = timeout(Duration::from_secs(2), async {
            loop {
                let Some(Ok(Message::Text(text))) = white.next().await else {
                    continue;
                };
                let v: Value = serde_json::from_str(text.as_str()).unwrap();
                if v["type"] != "match_state" {
                    return v;
                }
            }
        })
        .await
        .expect("an outcome");
        match first["type"].as_str().unwrap() {
            // (a) closed first: queued, pairs with someone new.
            "rematch_closed" => {
                next_of(&mut white, "welcome").await;
                next_of(&mut black, "rematch_closed").await;
                let mut carol = connect(&url).await;
                send(&mut carol, json!({"type": "join", "name": "carol"})).await;
                next_of(&mut carol, "welcome").await;
                assert_eq!(
                    next_of(&mut white, "match_started").await["opponent_name"],
                    "carol"
                );
            }
            // (b) the rematch won: no welcome, no queue seat.
            "match_started" => {
                assert_eq!(first["side"], "black");
                next_of(&mut black, "match_started").await;
                let mut carol = connect(&url).await;
                send(&mut carol, json!({"type": "join", "name": "carol"})).await;
                next_of(&mut carol, "welcome").await;
                let later = timeout(Duration::from_millis(300), carol.next()).await;
                assert!(later.is_err(), "carol should still be waiting: {later:?}");
            }
            other => panic!("unexpected outcome {other}"),
        }
    }

    // G6: accepting and dropping at once never strands the new seat.
    #[tokio::test]
    async fn accepting_then_disconnecting_leaves_the_fresh_match() {
        let url = serve().await;
        let ((mut white, _), (mut black, _)) = finished_sides(&url).await;
        send(&mut white, json!({"type": "offer_rematch"})).await;
        next_of(&mut white, "rematch_offered").await;
        next_of(&mut black, "rematch_offered").await;
        send(&mut black, json!({"type": "accept_rematch"})).await;
        drop(black);
        next_of(&mut white, "match_started").await;
        // Either black's new seat is away, or it never took it and forfeits.
        let outcome = timeout(Duration::from_secs(2), async {
            loop {
                let Some(Ok(Message::Text(text))) = white.next().await else {
                    continue;
                };
                let v: Value = serde_json::from_str(text.as_str()).unwrap();
                if v["type"] == "match_ended" || v["opponent_away_ms"].as_u64().is_some() {
                    return v;
                }
            }
        })
        .await
        .expect("black's seat should be away or gone");
        if outcome["type"] == "match_ended" {
            assert_eq!(outcome["result"]["reason"], "opponent_left");
        }
    }

    // ---- binary hot path (plan binary-wire S1-S4) ---------------------------

    /// The next binary snapshot, decoded (skipping text frames). Fails after 2 s.
    async fn next_binary_snapshot(ws: &mut Client) -> (u64, u32, usize) {
        timeout(Duration::from_secs(2), async {
            loop {
                let msg = ws
                    .next()
                    .await
                    .expect("socket closed")
                    .expect("socket error");
                let Message::Binary(bytes) = msg else {
                    continue;
                };
                let Ok(shared::protocol::ServerMessage::Snapshot {
                    tick,
                    ack_input_seq,
                    entities,
                    ..
                }) = shared::wire::decode_snapshot(&bytes)
                else {
                    panic!("a binary frame that is no snapshot");
                };
                return (tick, ack_input_seq, entities.len());
            }
        })
        .await
        .expect("timed out waiting for a binary snapshot")
    }

    /// Reads snapshots until one acknowledges `seq`. Fails after 2 s.
    async fn until_acked(ws: &mut Client, seq: u32) {
        timeout(Duration::from_secs(2), async {
            while next_binary_snapshot(ws).await.1 < seq {}
        })
        .await
        .expect("input never acknowledged");
    }

    #[tokio::test]
    async fn s1_snapshots_arrive_as_binary_frames() {
        let url = serve().await;
        let ((mut white, _), (mut black, _)) = sides(&url).await;
        into_duel(&mut white, &mut black).await;
        let (tick, _, entities) = next_binary_snapshot(&mut white).await;
        assert!(tick > 0);
        assert_eq!(entities, 2);
    }

    #[tokio::test]
    async fn s2_a_binary_input_reaches_the_match() {
        let url = serve().await;
        let ((mut white, _), (mut black, _)) = sides(&url).await;
        into_duel(&mut white, &mut black).await;
        let mut frame = shared::protocol::InputFrame::neutral(1, 0.0, 0.0);
        frame.move_z = 1.0;
        let bytes = shared::wire::encode_input(&frame).unwrap();
        white.send(Message::Binary(bytes.into())).await.unwrap();
        until_acked(&mut white, 1).await;
    }

    #[tokio::test]
    async fn s4_a_json_input_is_still_accepted() {
        let url = serve().await;
        let ((mut white, _), (mut black, _)) = sides(&url).await;
        into_duel(&mut white, &mut black).await;
        let input = json!({"type": "input", "seq": 1, "move_x": 0, "move_z": 1,
                           "yaw": 0, "pitch": 0, "fire": false});
        send(&mut white, input).await;
        until_acked(&mut white, 1).await;
    }

    #[tokio::test]
    async fn s3_a_garbage_binary_frame_is_dropped_and_the_session_goes_on() {
        let url = serve().await;
        let mut a = connect(&url).await;
        a.send(Message::Binary(vec![0xff, 0x00].into()))
            .await
            .unwrap();
        send(&mut a, json!({"type": "ping", "t": 1.5})).await;
        assert_eq!(next_of(&mut a, "pong").await["t"], 1.5);
    }

    // ---- socket limits (plan socket-limits) ---------------------------------

    /// The next frame within 2 s: `None` when the socket closed, errored or ended.
    async fn next_frame(ws: &mut Client) -> Option<Message> {
        match timeout(Duration::from_secs(2), ws.next()).await {
            Ok(Some(Ok(Message::Close(_)))) | Ok(Some(Err(_))) | Ok(None) => None,
            Ok(Some(Ok(m))) => Some(m),
            Err(_) => panic!("no frame within 2 s"),
        }
    }

    // W1 (size)
    #[tokio::test]
    async fn an_oversized_message_closes_the_socket() {
        let metrics = crate::metrics::Metrics::default();
        let url = serve_limited(Default::default(), metrics.clone()).await;
        let mut ok = connect(&url).await;
        ok.send(Message::Text("x".repeat(4000).into()))
            .await
            .unwrap();
        assert_eq!(next_of(&mut ok, "error").await["type"], "error");
        let mut big = connect(&url).await;
        big.send(Message::Text("x".repeat(5000).into()))
            .await
            .unwrap();
        assert!(next_frame(&mut big).await.is_none(), "closed");
        let counted = || metrics.socket_limits(crate::metrics::LimitReason::Oversize);
        for _ in 0..50 {
            if counted() == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(counted(), 1);
    }

    /// Wait up to 1 s for `read` to reach `want`.
    async fn settles(read: impl Fn() -> u64, want: u64) -> u64 {
        for _ in 0..50 {
            if read() == want {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        read()
    }

    // W2
    #[tokio::test]
    async fn json_over_the_rate_is_dropped_unanswered() {
        use crate::metrics::LimitReason::Dropped;
        let metrics = crate::metrics::Metrics::default();
        let limits = limits::SocketLimits {
            json: limits::Rate {
                per_sec: 1,
                burst: 3,
            },
            ..Default::default()
        };
        let mut ws = connect(&serve_limited(limits, metrics.clone()).await).await;
        for t in 0..6 {
            send(&mut ws, json!({"type": "ping", "t": t})).await;
        }
        for _ in 0..3 {
            next_of(&mut ws, "pong").await;
        }
        let more = timeout(Duration::from_millis(500), ws.next()).await;
        assert!(more.is_err(), "no fourth answer: {more:?}");
        assert_eq!(settles(|| metrics.socket_limits(Dropped), 3).await, 3);
    }

    // W2 (D2, D6b): protocol Pings take JSON tokens, binary messages input tokens.
    #[tokio::test]
    async fn pings_and_binary_messages_take_tokens_too() {
        use crate::metrics::LimitReason::Dropped;
        let one = limits::Rate {
            per_sec: 1,
            burst: 1,
        };
        let metrics = crate::metrics::Metrics::default();
        let limits = limits::SocketLimits {
            json: one,
            ..Default::default()
        };
        let mut ws = connect(&serve_limited(limits, metrics.clone()).await).await;
        for _ in 0..3 {
            ws.send(Message::Ping(Default::default())).await.unwrap();
        }
        assert_eq!(settles(|| metrics.socket_limits(Dropped), 2).await, 2);

        let metrics = crate::metrics::Metrics::default();
        let limits = limits::SocketLimits {
            input: one,
            ..Default::default()
        };
        let mut ws = connect(&serve_limited(limits, metrics.clone()).await).await;
        for _ in 0..3 {
            ws.send(Message::Binary(vec![0u8; 8].into())).await.unwrap();
        }
        assert_eq!(settles(|| metrics.socket_limits(Dropped), 2).await, 2);
    }

    // W3
    #[tokio::test]
    async fn a_flood_closes_the_socket_as_a_policy_violation() {
        use crate::metrics::LimitReason::Abuse;
        use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
        let metrics = crate::metrics::Metrics::default();
        let limits = limits::SocketLimits {
            json: limits::Rate {
                per_sec: 1,
                burst: 1,
            },
            abuse_drops: 5,
            ..Default::default()
        };
        let mut ws = connect(&serve_limited(limits, metrics.clone()).await).await;
        for t in 0..10 {
            send(&mut ws, json!({"type": "ping", "t": t})).await;
        }
        let close = timeout(Duration::from_secs(2), async {
            loop {
                match ws.next().await {
                    Some(Ok(Message::Close(frame))) => return frame,
                    Some(Ok(_)) => continue,
                    other => panic!("no close frame: {other:?}"),
                }
            }
        })
        .await
        .expect("closed within 2 s")
        .expect("a close frame");
        assert_eq!(close.code, CloseCode::Policy);
        assert_eq!(settles(|| metrics.socket_limits(Abuse), 1).await, 1);
    }

    // W4
    #[tokio::test]
    async fn a_silent_socket_is_closed_but_one_that_answers_pings_is_not() {
        use crate::metrics::LimitReason::Idle;
        use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
        let metrics = crate::metrics::Metrics::default();
        let limits = limits::SocketLimits {
            ping_every: Duration::from_millis(50),
            idle_after: Duration::from_millis(400),
            ..Default::default()
        };
        let answering = crate::metrics::Metrics::default();
        let url = serve_limited(limits.clone(), answering.clone()).await;

        // Reading answers each Ping with a Pong: the socket stays open.
        let mut alive = connect(&url).await;
        let mut pings = 0;
        let end = tokio::time::Instant::now() + Duration::from_secs(1);
        while let Ok(frame) = tokio::time::timeout_at(end, alive.next()).await {
            match frame {
                Some(Ok(Message::Ping(_))) => pings += 1,
                other => panic!("the answering socket got {other:?}"),
            }
        }
        assert!(pings >= 1, "pinged");
        assert_eq!(answering.socket_limits(Idle), 0);

        // Silent, on a server whose pings come after the idle limit (a read
        // Ping would make tungstenite write its Pong to the closed socket
        // first): the first frame is a Close 1001.
        let slow_pings = limits::SocketLimits {
            ping_every: Duration::from_secs(10),
            ..limits
        };
        let mut silent = connect(&serve_limited(slow_pings, metrics.clone()).await).await;
        tokio::time::sleep(Duration::from_millis(900)).await;
        let close = match timeout(Duration::from_secs(2), silent.next()).await {
            Ok(Some(Ok(Message::Close(Some(frame))))) => frame,
            other => panic!("expected a close frame: {other:?}"),
        };
        assert_eq!(close.code, CloseCode::Away);
        assert_eq!(settles(|| metrics.socket_limits(Idle), 1).await, 1);
    }

    // ---- server restart (plan server-restart) -----------------------------

    /// `serve`, also returning its **Server restart** handle and state.
    async fn serve_restartable() -> (String, crate::shutdown::Shutdown, Arc<AppState>) {
        let shutdown = crate::shutdown::Shutdown::default();
        let state = Arc::new(AppState {
            socket_limits: Default::default(),
            shutdown: shutdown.clone(),
            metrics: Default::default(),
            trusted_proxies: Vec::new(),
            report_limit: Default::default(),
            throttle: None,
            matchmaker: Matchmaker::new(Storage::none()).shutdown(shutdown.clone()),
            storage: Storage::none(),
            accounts: None,
            sessions: None,
            history: None,
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = router(state.clone(), None);
        tokio::spawn(async move { super::serve(listener, app).await.unwrap() });
        (format!("ws://{addr}/ws"), shutdown, state)
    }

    const GRACE: Duration = Duration::from_secs(300);

    // W1
    #[tokio::test]
    async fn an_open_socket_is_told_of_the_restart() {
        let (url, shutdown, _) = serve_restartable().await;
        let mut ws = connect(&url).await;
        // The session is up once it answers.
        send(&mut ws, json!({"type": "ping", "t": 1})).await;
        next_of(&mut ws, "pong").await;
        shutdown.begin(GRACE);
        let notice = next_of(&mut ws, "server_restarting").await;
        let ms = notice["ends_in_ms"].as_u64().unwrap();
        assert!(ms > 0 && ms <= 300_000, "{ms}");
    }

    // W2
    #[tokio::test]
    async fn nobody_is_paired_during_a_restart() {
        let (url, shutdown, _) = serve_restartable().await;
        shutdown.begin(GRACE);
        let mut a = connect(&url).await;
        let mut b = connect(&url).await;
        for ws in [&mut a, &mut b] {
            next_of(ws, "server_restarting").await;
            send(ws, json!({"type": "join", "name": "x"})).await;
            next_of(ws, "server_restarting").await;
        }
        let more = timeout(Duration::from_millis(300), a.next()).await;
        assert!(more.is_err(), "nothing else: {more:?}");
    }

    // W3
    #[tokio::test]
    async fn a_queued_player_leaves_the_queue_at_the_restart() {
        let (url, shutdown, state) = serve_restartable().await;
        let mut ws = connect(&url).await;
        send(&mut ws, json!({"type": "join", "name": "alice"})).await;
        next_of(&mut ws, "welcome").await;
        assert_eq!(
            state
                .matchmaker
                .queue_lengths()
                .iter()
                .map(|(_, n)| n)
                .sum::<usize>(),
            1
        );
        shutdown.begin(GRACE);
        next_of(&mut ws, "server_restarting").await;
        // Out of the queue: back to idle.
        send(&mut ws, json!({"type": "leave_queue"})).await;
        assert_eq!(next_of(&mut ws, "error").await["message"], "not queued");
        assert_eq!(
            state
                .matchmaker
                .queue_lengths()
                .iter()
                .map(|(_, n)| n)
                .sum::<usize>(),
            0
        );
    }

    // W4
    #[tokio::test]
    async fn an_open_invite_closes_at_the_restart() {
        let (url, shutdown, state) = serve_restartable().await;
        let mut ws = connect(&url).await;
        send(
            &mut ws,
            json!({"type": "create_invite", "name": "alice", "time_control": "3+2"}),
        )
        .await;
        next_of(&mut ws, "welcome").await;
        let code = next_of(&mut ws, "invite_created").await["code"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(state.matchmaker.invite_preview(&code).is_some());
        shutdown.begin(GRACE);
        next_of(&mut ws, "server_restarting").await;
        assert!(state.matchmaker.invite_preview(&code).is_none());
    }

    // P1
    #[tokio::test]
    async fn practice_ends_at_the_restart() {
        let (url, shutdown, _) = serve_restartable().await;
        let mut ws = connect(&url).await;
        send(
            &mut ws,
            json!({"type": "start_practice", "name": "alice", "piece": "rook", "arena": null}),
        )
        .await;
        next_of(&mut ws, "welcome").await;
        next_of(&mut ws, "practice_started").await;
        shutdown.begin(GRACE);
        // Practice stats may come between; the notice, then the end.
        let mut seen = Vec::new();
        timeout(Duration::from_secs(2), async {
            while seen.last().map(String::as_str) != Some("practice_ended") {
                let Some(Ok(Message::Text(text))) = ws.next().await else {
                    continue;
                };
                let v: Value = serde_json::from_str(text.as_str()).unwrap();
                let ty = v["type"].as_str().unwrap().to_string();
                if ty != "practice_stats" && ty != "match_state" {
                    seen.push(ty);
                }
            }
        })
        .await
        .expect("practice ended within 2 s");
        assert_eq!(seen, ["server_restarting", "practice_ended"]);
    }

    // W5
    #[tokio::test]
    async fn a_socket_opened_during_a_restart_is_told_first() {
        let (url, shutdown, _) = serve_restartable().await;
        shutdown.begin(GRACE);
        let mut ws = connect(&url).await;
        next_of(&mut ws, "server_restarting").await;
    }

    /// `serve` with these **Socket limits** and metrics.
    async fn serve_limited(
        limits: limits::SocketLimits,
        metrics: crate::metrics::Metrics,
    ) -> String {
        let state = Arc::new(AppState {
            socket_limits: limits,
            shutdown: Default::default(),
            metrics,
            trusted_proxies: Vec::new(),
            report_limit: Default::default(),
            throttle: None,
            matchmaker: Matchmaker::new(Storage::none()),
            storage: Storage::none(),
            accounts: None,
            sessions: None,
            history: None,
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { super::serve(listener, router(state, None)).await.unwrap() });
        format!("ws://{addr}/ws")
    }
}
