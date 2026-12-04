//! REST auth endpoints (plan accounts D1): `POST /api/auth/{signup,login,logout}`.

use std::{net::SocketAddr, sync::Arc};

use axum::{
    extract::{rejection::JsonRejection, ConnectInfo, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Extension, Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use shared::protocol::AccountSummary;

use crate::{
    services::{
        accounts::{Account, AccountStore, CreateError, LoginError},
        session_tokens::{SessionPayload, SessionStore, SessionUnavailable},
        throttle::{self, Limit},
    },
    AppState,
};

#[derive(Deserialize)]
struct Credentials {
    username: String,
    password: String,
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/auth/signup", post(signup))
        .route("/api/auth/login", post(login))
        .route("/api/auth/logout", post(logout))
}

fn error(status: StatusCode, message: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": message })))
}

/// The client's counter key part; `None` when nothing is throttled (no Redis)
/// or the peer address is unknown (router tests, D11).
fn client_key(
    state: &AppState,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: &HeaderMap,
) -> Option<String> {
    let Extension(ConnectInfo(peer)) = peer?;
    state.throttle.as_ref()?.client_key(Some(peer), headers)
}

/// Count the attempt on `counters`; the 429 to answer if it is refused (D7, D15).
async fn over_limit(state: &AppState, counters: &[(String, Limit)]) -> Option<Response> {
    let wait = state.throttle.as_ref()?.attempt(counters).await.err()?;
    Some(
        (
            StatusCode::TOO_MANY_REQUESTS,
            [(
                header::RETRY_AFTER,
                throttle::retry_after_secs(wait).to_string(),
            )],
            Json(json!({ "error": "too many attempts" })),
        )
            .into_response(),
    )
}

/// Both stores, borrowed from the app state.
type Stores<'a> = (&'a Arc<dyn AccountStore>, &'a Arc<dyn SessionStore>);

/// Both stores are required for anything but logout (D9).
fn stores(state: &AppState) -> Option<Stores<'_>> {
    match (&state.accounts, &state.sessions) {
        (Some(accounts), Some(sessions)) => Some((accounts, sessions)),
        _ => None,
    }
}

/// Store a session for a just-verified account and answer `{token, account}`
/// with `status`; a token that could not be stored is a 500, never handed out.
async fn start_session(
    sessions: &Arc<dyn SessionStore>,
    account: Account,
    summary: AccountSummary,
    status: StatusCode,
) -> (StatusCode, Json<Value>) {
    let payload = SessionPayload {
        account_id: account.id,
        username: account.username,
        summary,
    };
    match sessions.create(&payload).await {
        Ok(token) => (
            status,
            Json(json!({ "token": token, "account": payload.summary })),
        ),
        Err(SessionUnavailable) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not start a session",
        ),
    }
}

/// Order (plan auth-throttle): parse (400) → stores (503) → count (429) → create.
async fn signup(
    State(state): State<Arc<AppState>>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    body: Result<Json<Credentials>, JsonRejection>,
) -> Response {
    let Json(credentials) = match body {
        Ok(parsed) => parsed,
        Err(e) => {
            return error(StatusCode::BAD_REQUEST, &format!("bad request: {e}")).into_response()
        }
    };
    let Some((accounts, sessions)) = stores(&state) else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "accounts are unavailable").into_response();
    };
    let ip_key = client_key(&state, peer, &headers).map(|c| format!("throttle:signup_ip:{c}"));
    if let Some(key) = &ip_key {
        if let Some(refused) = over_limit(&state, &[(key.clone(), throttle::SIGNUP_IP)]).await {
            return refused;
        }
    }
    let created = accounts
        .create(&credentials.username, &credentials.password)
        .await;
    // Only created accounts and taken usernames count (D4); a refused (429)
    // signup returned above and is never refunded.
    if !matches!(created, Ok(_) | Err(CreateError::UsernameTaken)) {
        if let Some(key) = &ip_key {
            throttle::refund(&state, key).await;
        }
    }
    match created {
        Ok((account, summary)) => {
            start_session(sessions, account, summary, StatusCode::CREATED).await
        }
        Err(CreateError::InvalidUsername) => error(
            StatusCode::BAD_REQUEST,
            "invalid username: 3-20 characters of A-Z a-z 0-9 _ -",
        ),
        Err(CreateError::InvalidPassword) => {
            error(StatusCode::BAD_REQUEST, "password must be 8-128 characters")
        }
        Err(CreateError::UsernameTaken) => error(StatusCode::CONFLICT, "username is taken"),
        Err(CreateError::Unavailable) => {
            error(StatusCode::INTERNAL_SERVER_ERROR, "account creation failed")
        }
    }
    .into_response()
}

/// Order (plan auth-throttle): parse (400) → stores (503) → count (429) → verify.
async fn login(
    State(state): State<Arc<AppState>>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    body: Result<Json<Credentials>, JsonRejection>,
) -> Response {
    let Json(credentials) = match body {
        Ok(parsed) => parsed,
        Err(e) => {
            return error(StatusCode::BAD_REQUEST, &format!("bad request: {e}")).into_response()
        }
    };
    let Some((accounts, sessions)) = stores(&state) else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "accounts are unavailable").into_response();
    };
    let user_key = throttle::login_user_key(&credentials.username);
    let mut counters = vec![(user_key.clone(), throttle::LOGIN_USER)];
    if let Some(client) = client_key(&state, peer, &headers) {
        counters.push((format!("throttle:login_ip:{client}"), throttle::LOGIN_IP));
    }
    if let Some(refused) = over_limit(&state, &counters).await {
        return refused;
    }
    match accounts
        .verify_login(&credentials.username, &credentials.password)
        .await
    {
        Ok((account, summary)) => {
            // A success clears the username's count, not the IP's (D5).
            throttle::clear(&state, &user_key).await;
            start_session(sessions, account, summary, StatusCode::OK).await
        }
        Err(LoginError::WrongCredentials) => {
            error(StatusCode::UNAUTHORIZED, "wrong username or password")
        }
        Err(LoginError::Unavailable) => {
            error(StatusCode::SERVICE_UNAVAILABLE, "accounts are unavailable")
        }
    }
    .into_response()
}

/// The session token in an `Authorization: Bearer <token>` header, if any.
pub(crate) fn bearer(headers: &axum::http::HeaderMap) -> Option<&str> {
    headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
}

/// Idempotent: unknown tokens, missing headers and malformed Authorization
/// values are all a 204 no-op (D1).
async fn logout(State(state): State<Arc<AppState>>, headers: axum::http::HeaderMap) -> StatusCode {
    if let (Some(sessions), Some(token)) = (&state.sessions, bearer(&headers)) {
        sessions.delete(token).await;
    }
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, time::Duration};

    use axum::{
        body::Body,
        http::{Request, StatusCode},
        Router,
    };
    use serde_json::{json, Value};
    use shared::protocol::AccountSummary;
    use tower::ServiceExt;

    use crate::{
        services::{
            accounts::{
                Account, AccountProfile, AccountStore, CreateError, DeleteError, LoginError,
                MemoryAccountStore, PasswordChangeError, ProfileUnavailable,
            },
            leaderboard::Standing,
            matchmaking::Matchmaker,
            session_tokens::{MemorySessionStore, SessionStore},
            throttle::{AttemptStore, MemoryAttemptStore, StoreUnavailable, Throttle},
        },
        storage::Storage,
        AppState,
    };

    fn app(
        accounts: Option<Arc<dyn AccountStore>>,
        sessions: Option<Arc<dyn SessionStore>>,
    ) -> Router {
        app_with(accounts, sessions, None)
    }

    /// The router with attempt limits counted in `store` (plan auth-throttle).
    fn throttled(store: Arc<dyn AttemptStore>) -> Router {
        app_with(
            Some(Arc::new(MemoryAccountStore::new())),
            Some(Arc::new(MemorySessionStore::new())),
            Some(Throttle::new(store, Vec::new())),
        )
    }

    fn app_with(
        accounts: Option<Arc<dyn AccountStore>>,
        sessions: Option<Arc<dyn SessionStore>>,
        throttle: Option<Throttle>,
    ) -> Router {
        let state = Arc::new(AppState {
            socket_limits: Default::default(),
            shutdown: Default::default(),
            metrics: crate::metrics::Metrics::default(),
            trusted_proxies: Vec::new(),
            report_limit: Default::default(),
            throttle,
            matchmaker: Matchmaker::new(Storage::none()),
            storage: Storage::none(),
            accounts,
            sessions,
            history: None,
        });
        crate::gateway::router(state, None)
    }

    async fn post(app: &Router, path: &str, body: Value) -> (axum::http::StatusCode, Value) {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(path)
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, value)
    }

    /// A login's status and `Retry-After` header (plan auth-throttle).
    async fn login(app: &Router, username: &str, password: &str) -> (StatusCode, Option<u64>) {
        let body = json!({"username": username, "password": password}).to_string();
        send(app, "/api/auth/login", None, body).await
    }

    /// A login from `peer`, as the served app would see it (D11).
    async fn login_from(
        app: &Router,
        peer: &str,
        username: &str,
        password: &str,
    ) -> (StatusCode, Option<u64>) {
        let body = json!({"username": username, "password": password}).to_string();
        send(app, "/api/auth/login", Some(peer), body).await
    }

    /// POST `body` to `path`, from `peer` if given; the status and `Retry-After`.
    async fn send(
        app: &Router,
        path: &str,
        peer: Option<&str>,
        body: String,
    ) -> (StatusCode, Option<u64>) {
        send_forwarded(app, path, peer, None, body).await
    }

    /// [`send`] with an `X-Forwarded-For` header.
    async fn send_forwarded(
        app: &Router,
        path: &str,
        peer: Option<&str>,
        forwarded_for: Option<&str>,
        body: String,
    ) -> (StatusCode, Option<u64>) {
        let mut request = Request::builder()
            .method("POST")
            .uri(path)
            .header("content-type", "application/json");
        if let Some(value) = forwarded_for {
            request = request.header("x-forwarded-for", value);
        }
        let mut request = request.body(Body::from(body)).unwrap();
        if let Some(peer) = peer {
            let addr: std::net::SocketAddr = format!("{peer}:40000").parse().unwrap();
            request
                .extensions_mut()
                .insert(axum::extract::ConnectInfo(addr));
        }
        let response = app.clone().oneshot(request).await.unwrap();
        let retry = response
            .headers()
            .get("retry-after")
            .map(|v| v.to_str().unwrap().parse().unwrap());
        (response.status(), retry)
    }

    async fn signup(app: &Router, username: &str) -> StatusCode {
        post(
            app,
            "/api/auth/signup",
            json!({"username": username, "password": RIGHT}),
        )
        .await
        .0
    }

    const RIGHT: &str = "hunter2hunter2";
    const WRONG: &str = "hunter2wrong";

    /// T1: ten wrong passwords lock the username; even the right one is a 429.
    #[tokio::test]
    async fn a_username_is_refused_after_ten_failed_logins() {
        let app = throttled(Arc::new(MemoryAttemptStore::new()));
        assert_eq!(signup(&app, "alice").await, StatusCode::CREATED);
        for _ in 0..10 {
            assert_eq!(
                login(&app, "alice", WRONG).await.0,
                StatusCode::UNAUTHORIZED
            );
        }
        let (status, body) = post(
            &app,
            "/api/auth/login",
            json!({"username": "alice", "password": RIGHT}),
        )
        .await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(body, json!({"error": "too many attempts"}));
        let (status, retry) = login(&app, "alice", RIGHT).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        let retry = retry.expect("Retry-After");
        assert!((1..=900).contains(&retry), "{retry}");
    }

    /// A session store whose writes always fail (Redis down after startup).
    struct BrokenSessions;

    #[async_trait::async_trait]
    impl SessionStore for BrokenSessions {
        async fn create(
            &self,
            _: &crate::services::session_tokens::SessionPayload,
        ) -> Result<String, crate::services::session_tokens::SessionUnavailable> {
            Err(crate::services::session_tokens::SessionUnavailable)
        }
        async fn account_for_token(
            &self,
            _: &str,
        ) -> Option<crate::services::session_tokens::SessionPayload> {
            None
        }
        async fn delete(&self, _: &str) {}
        async fn delete_all(
            &self,
            _: uuid::Uuid,
        ) -> Result<(), crate::services::session_tokens::SessionUnavailable> {
            Err(crate::services::session_tokens::SessionUnavailable)
        }
        async fn delete_others(
            &self,
            _: uuid::Uuid,
            _: &str,
        ) -> Result<(), crate::services::session_tokens::SessionUnavailable> {
            Err(crate::services::session_tokens::SessionUnavailable)
        }
    }

    /// Ten wrong logins for `name`, each a 401.
    async fn fail_ten(app: &Router, name: &str) {
        for _ in 0..10 {
            assert_eq!(login(app, name, WRONG).await.0, StatusCode::UNAUTHORIZED);
        }
    }

    /// T2: the window ends 15 min after it opened.
    #[tokio::test]
    async fn a_locked_username_logs_in_again_after_the_window() {
        let store = Arc::new(MemoryAttemptStore::new());
        let app = throttled(store.clone());
        signup(&app, "alice").await;
        fail_ten(&app, "alice").await;
        assert_eq!(
            login(&app, "alice", RIGHT).await.0,
            StatusCode::TOO_MANY_REQUESTS
        );
        store.advance(Duration::from_secs(15 * 60 + 1));
        assert_eq!(login(&app, "alice", RIGHT).await.0, StatusCode::OK);
    }

    /// T3: a successful login clears the username's count.
    #[tokio::test]
    async fn a_successful_login_clears_the_username_count() {
        let app = throttled(Arc::new(MemoryAttemptStore::new()));
        signup(&app, "alice").await;
        for _ in 0..9 {
            login(&app, "alice", WRONG).await;
        }
        assert_eq!(login(&app, "alice", RIGHT).await.0, StatusCode::OK);
        fail_ten(&app, "alice").await;
        assert_eq!(
            login(&app, "alice", WRONG).await.0,
            StatusCode::TOO_MANY_REQUESTS
        );
    }

    /// T4: the count is per username case-insensitively.
    #[tokio::test]
    async fn username_counts_ignore_case() {
        let app = throttled(Arc::new(MemoryAttemptStore::new()));
        signup(&app, "alice").await;
        fail_ten(&app, "Alice").await;
        assert_eq!(
            login(&app, "ALICE", RIGHT).await.0,
            StatusCode::TOO_MANY_REQUESTS
        );
    }

    /// T5: an unknown username is counted like an existing one.
    #[tokio::test]
    async fn unknown_usernames_are_limited_the_same() {
        let app = throttled(Arc::new(MemoryAttemptStore::new()));
        fail_ten(&app, "nobody").await;
        let (status, retry) = login(&app, "nobody", WRONG).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert!(retry.is_some());
    }

    /// T11: refused attempts never extend the window.
    #[tokio::test]
    async fn refused_attempts_do_not_extend_the_window() {
        let store = Arc::new(MemoryAttemptStore::new());
        let app = throttled(store.clone());
        signup(&app, "alice").await;
        fail_ten(&app, "alice").await;
        assert_eq!(
            login(&app, "alice", WRONG).await.0,
            StatusCode::TOO_MANY_REQUESTS
        );
        store.advance(Duration::from_secs(14 * 60));
        for _ in 0..20 {
            assert_eq!(
                login(&app, "alice", WRONG).await.0,
                StatusCode::TOO_MANY_REQUESTS
            );
        }
        store.advance(Duration::from_secs(61));
        assert_eq!(login(&app, "alice", RIGHT).await.0, StatusCode::OK);
    }

    /// T12: concurrent attempts cannot slip past the limit.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn concurrent_logins_cannot_exceed_the_limit() {
        let app = throttled(Arc::new(MemoryAttemptStore::new()));
        signup(&app, "alice").await;
        let tries = (0..20).map(|_| {
            let app = app.clone();
            tokio::spawn(async move { login(&app, "alice", WRONG).await.0 })
        });
        let mut statuses = Vec::new();
        for t in tries {
            statuses.push(t.await.unwrap());
        }
        let refused = statuses
            .iter()
            .filter(|s| **s == StatusCode::TOO_MANY_REQUESTS)
            .count();
        assert_eq!(refused, 10, "{statuses:?}");
        assert_eq!(
            statuses.len() - refused,
            statuses
                .iter()
                .filter(|s| **s == StatusCode::UNAUTHORIZED)
                .count()
        );
    }

    /// An attempt store that is always down (Redis gone after startup).
    struct BrokenAttempts;

    #[async_trait::async_trait]
    impl AttemptStore for BrokenAttempts {
        async fn hit(&self, _: &str, _: Duration) -> Result<(u32, Duration), StoreUnavailable> {
            Err(StoreUnavailable)
        }
        async fn refund(&self, _: &str) -> Result<(), StoreUnavailable> {
            Err(StoreUnavailable)
        }
        async fn clear(&self, _: &str) -> Result<(), StoreUnavailable> {
            Err(StoreUnavailable)
        }
    }

    /// T13: a failing attempt store limits nothing (fail open, D8).
    #[tokio::test]
    async fn a_failing_attempt_store_lets_attempts_through() {
        let app = throttled(Arc::new(BrokenAttempts));
        for i in 0..8 {
            let (status, _) = signup_from(&app, "10.0.0.1", &format!("user{i}"), RIGHT).await;
            assert_eq!(status, StatusCode::CREATED);
        }
        signup(&app, "alice").await;
        for _ in 0..15 {
            assert_eq!(
                login(&app, "alice", WRONG).await.0,
                StatusCode::UNAUTHORIZED
            );
        }
        assert_eq!(login(&app, "alice", RIGHT).await.0, StatusCode::OK);
    }

    /// T15: without accounts the login is a 503 and nothing is counted.
    #[tokio::test]
    async fn nothing_is_counted_without_the_stores() {
        let store = Arc::new(MemoryAttemptStore::new());
        let app = app_with(None, None, Some(Throttle::new(store.clone(), Vec::new())));
        for _ in 0..12 {
            assert_eq!(
                login(&app, "alice", WRONG).await.0,
                StatusCode::SERVICE_UNAVAILABLE
            );
        }
        assert!(store.keys().is_empty());
    }

    /// T16: a huge username makes a short key.
    #[tokio::test]
    async fn a_huge_username_makes_a_bounded_key() {
        let store = Arc::new(MemoryAttemptStore::new());
        let app = throttled(store.clone());
        let huge = "É".repeat(500_000);
        assert_eq!(login(&app, &huge, WRONG).await.0, StatusCode::UNAUTHORIZED);
        let keys = store.keys();
        assert_eq!(keys.len(), 1);
        let name = keys[0].strip_prefix("throttle:login_user:").unwrap();
        assert_eq!(name, "é".repeat(32));
    }

    /// T6: thirty logins per IP per 15 min, across usernames.
    #[tokio::test]
    async fn an_ip_is_refused_after_thirty_logins() {
        let app = throttled(Arc::new(MemoryAttemptStore::new()));
        for i in 0..30 {
            let name = format!("user{i}");
            let (status, _) = login_from(&app, "10.0.0.1", &name, WRONG).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "attempt {i}");
        }
        let (status, retry) = login_from(&app, "10.0.0.1", "another", WRONG).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert!((1..=900).contains(&retry.unwrap()));
        assert_eq!(
            login_from(&app, "10.0.0.2", "another", WRONG).await.0,
            StatusCode::UNAUTHORIZED
        );
    }

    /// T7: malformed bodies are 400 and not counted.
    #[tokio::test]
    async fn malformed_logins_are_not_counted() {
        let app = throttled(Arc::new(MemoryAttemptStore::new()));
        for i in 0..40 {
            let body = if i % 2 == 0 {
                "{not json".to_string()
            } else {
                json!({"username": "alice"}).to_string()
            };
            let (status, _) = send(&app, "/api/auth/login", Some("10.0.0.1"), body).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
        }
        assert_eq!(
            login_from(&app, "10.0.0.1", "alice", WRONG).await.0,
            StatusCode::UNAUTHORIZED
        );
    }

    /// T10: with two limits over, `Retry-After` is the longer wait.
    #[tokio::test]
    async fn retry_after_is_the_longest_wait() {
        let store = Arc::new(MemoryAttemptStore::new());
        let app = throttled(store.clone());
        for i in 0..30 {
            login_from(&app, "10.0.0.1", &format!("user{i}"), WRONG).await;
        }
        store.advance(Duration::from_secs(5 * 60));
        for _ in 0..10 {
            let (status, _) = login_from(&app, "10.0.0.1", "bob", WRONG).await;
            assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        }
        let (status, retry) = login_from(&app, "10.0.0.1", "bob", WRONG).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(retry, Some(900), "bob's window, not the IP's 600 s");
        let (_, retry) = login_from(&app, "10.0.0.1", "carol", WRONG).await;
        assert_eq!(retry, Some(600), "only the IP's window");
    }

    /// T14: without a peer address only the username limit applies (D11).
    #[tokio::test]
    async fn without_a_peer_only_usernames_are_limited() {
        let app = throttled(Arc::new(MemoryAttemptStore::new()));
        for i in 0..40 {
            let (status, _) = login(&app, &format!("user{i}"), WRONG).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED);
        }
        fail_ten(&app, "alice").await;
        assert_eq!(
            login(&app, "alice", WRONG).await.0,
            StatusCode::TOO_MANY_REQUESTS
        );
    }

    /// A signup from `peer`; the status and `Retry-After`.
    async fn signup_from(
        app: &Router,
        peer: &str,
        username: &str,
        password: &str,
    ) -> (StatusCode, Option<u64>) {
        let body = json!({"username": username, "password": password}).to_string();
        send(app, "/api/auth/signup", Some(peer), body).await
    }

    /// T8: five signups per IP per hour, `username is taken` included.
    #[tokio::test]
    async fn an_ip_is_refused_after_five_signups() {
        let store = Arc::new(MemoryAttemptStore::new());
        let app = throttled(store.clone());
        for (name, expected) in [
            ("a1x", StatusCode::CREATED),
            ("a2x", StatusCode::CREATED),
            ("a1x", StatusCode::CONFLICT),
            ("a3x", StatusCode::CREATED),
            ("a3x", StatusCode::CONFLICT),
        ] {
            assert_eq!(signup_from(&app, "10.0.0.1", name, RIGHT).await.0, expected);
        }
        let (status, retry) = signup_from(&app, "10.0.0.1", "a4x", RIGHT).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert!((1..=3600).contains(&retry.unwrap()));
        assert_eq!(
            signup_from(&app, "10.0.0.2", "a4x", RIGHT).await.0,
            StatusCode::CREATED
        );
        store.advance(Duration::from_secs(3601));
        assert_eq!(
            signup_from(&app, "10.0.0.1", "a5x", RIGHT).await.0,
            StatusCode::CREATED
        );
    }

    /// T9: invalid signups (400) are refunded.
    #[tokio::test]
    async fn invalid_signups_are_not_counted() {
        let app = throttled(Arc::new(MemoryAttemptStore::new()));
        for i in 0..10 {
            let (name, password) = if i % 2 == 0 {
                ("ab", RIGHT)
            } else {
                ("valid", "short")
            };
            let (status, _) = signup_from(&app, "10.0.0.1", name, password).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
        }
        for i in 0..5 {
            let (status, _) = signup_from(&app, "10.0.0.1", &format!("u{i}x"), RIGHT).await;
            assert_eq!(status, StatusCode::CREATED, "signup {i}");
        }
    }

    /// Behind a trusted proxy each forwarded client has its own IP count (D9).
    #[tokio::test]
    async fn clients_behind_a_trusted_proxy_are_counted_apart() {
        let trusted = crate::services::throttle::parse_trusted("172.16.0.0/12").unwrap();
        let app = app_with(
            Some(Arc::new(MemoryAccountStore::new())),
            Some(Arc::new(MemorySessionStore::new())),
            Some(Throttle::new(Arc::new(MemoryAttemptStore::new()), trusted)),
        );
        let via_proxy = |client: &'static str, name: String| {
            let app = app.clone();
            async move {
                let body = json!({"username": name, "password": WRONG}).to_string();
                send_forwarded(
                    &app,
                    "/api/auth/login",
                    Some("172.18.0.1"),
                    Some(client),
                    body,
                )
                .await
                .0
            }
        };
        for i in 0..30 {
            assert_eq!(
                via_proxy("1.2.3.4", format!("user{i}")).await,
                StatusCode::UNAUTHORIZED
            );
        }
        assert_eq!(
            via_proxy("1.2.3.4", "another".into()).await,
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(
            via_proxy("5.6.7.8", "another".into()).await,
            StatusCode::UNAUTHORIZED
        );
    }

    /// A successful login clears the username's count, not the IP's (D3, D5).
    #[tokio::test]
    async fn successful_logins_still_count_against_the_ip() {
        let app = throttled(Arc::new(MemoryAttemptStore::new()));
        signup(&app, "alice").await;
        for _ in 0..30 {
            assert_eq!(
                login_from(&app, "10.0.0.1", "alice", RIGHT).await.0,
                StatusCode::OK
            );
        }
        assert_eq!(
            login_from(&app, "10.0.0.1", "alice", RIGHT).await.0,
            StatusCode::TOO_MANY_REQUESTS
        );
    }

    /// Accounts whose creation always fails (PostgreSQL down after startup).
    struct FailingCreate(MemoryAccountStore);

    #[async_trait::async_trait]
    impl AccountStore for FailingCreate {
        async fn create(&self, _: &str, _: &str) -> Result<(Account, AccountSummary), CreateError> {
            Err(CreateError::Unavailable)
        }
        async fn verify_login(
            &self,
            username: &str,
            password: &str,
        ) -> Result<(Account, AccountSummary), LoginError> {
            self.0.verify_login(username, password).await
        }
        async fn profile(
            &self,
            id: uuid::Uuid,
        ) -> Result<Option<AccountProfile>, ProfileUnavailable> {
            self.0.profile(id).await
        }
        async fn change_password(
            &self,
            id: uuid::Uuid,
            current: &str,
            new: &str,
        ) -> Result<(), PasswordChangeError> {
            self.0.change_password(id, current, new).await
        }
        async fn delete(&self, id: uuid::Uuid, password: &str) -> Result<(), DeleteError> {
            self.0.delete(id, password).await
        }
        async fn standings(&self) -> Result<Vec<Standing>, ProfileUnavailable> {
            self.0.standings().await
        }
    }

    /// A failed creation (500) is refunded like an invalid signup (D4).
    #[tokio::test]
    async fn failed_creations_are_not_counted() {
        let store = Arc::new(MemoryAttemptStore::new());
        let app = app_with(
            Some(Arc::new(FailingCreate(MemoryAccountStore::new()))),
            Some(Arc::new(MemorySessionStore::new())),
            Some(Throttle::new(store.clone(), Vec::new())),
        );
        for _ in 0..8 {
            let (status, _) = signup_from(&app, "10.0.0.1", "alice", RIGHT).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        }
        assert!(store.keys().is_empty());
    }

    /// A token that was never stored is never handed out (review B1): 500.
    #[tokio::test]
    async fn a_failed_session_write_is_a_500_not_a_dead_token() {
        let accounts: Arc<dyn AccountStore> = Arc::new(MemoryAccountStore::new());
        let app = app(Some(accounts), Some(Arc::new(BrokenSessions)));
        let creds = json!({"username": "neo", "password": "hunter2hunter2"});
        let (status, body) = post(&app, "/api/auth/signup", creds.clone()).await;
        assert_eq!(status, axum::http::StatusCode::INTERNAL_SERVER_ERROR);
        assert!(body["error"].is_string() && body.get("token").is_none());
        let (status, body) = post(&app, "/api/auth/login", creds).await;
        assert_eq!(status, axum::http::StatusCode::INTERNAL_SERVER_ERROR);
        assert!(body.get("token").is_none());
    }

    /// Signup returns a token and a fresh summary (201).
    #[tokio::test]
    async fn signup_returns_token_and_summary() {
        let app = app(
            Some(Arc::new(MemoryAccountStore::new())),
            Some(Arc::new(MemorySessionStore::new())),
        );
        let (status, body) = post(
            &app,
            "/api/auth/signup",
            json!({"username": "neo", "password": "hunter2hunter2"}),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::CREATED);
        assert!(!body["token"].as_str().unwrap().is_empty());
        assert_eq!(
            body["account"],
            // A new account's rating is provisional (plan glicko-ratings D6).
            json!({"username": "neo", "matches_played": 0, "matches_won": 0, "rating": 1200, "provisional": true})
        );
    }

    /// Usernames are unique case-insensitively (409).
    #[tokio::test]
    async fn signup_rejects_duplicate_case_insensitively() {
        let app = app(
            Some(Arc::new(MemoryAccountStore::new())),
            Some(Arc::new(MemorySessionStore::new())),
        );
        let creds = json!({"username": "Neo", "password": "hunter2hunter2"});
        assert_eq!(
            post(&app, "/api/auth/signup", creds.clone()).await.0,
            axum::http::StatusCode::CREATED
        );
        let (status, body) = post(&app, "/api/auth/signup", creds).await;
        assert_eq!(status, axum::http::StatusCode::CONFLICT);
        assert!(body["error"].as_str().unwrap().contains("taken"));
    }

    /// Invalid credentials are 400 with a message.
    #[tokio::test]
    async fn signup_rejects_bad_credentials() {
        let app = app(
            Some(Arc::new(MemoryAccountStore::new())),
            Some(Arc::new(MemorySessionStore::new())),
        );
        for creds in [
            json!({"username": "ab", "password": "hunter2hunter2"}),
            json!({"username": "neo", "password": "1234567"}),
        ] {
            let (status, body) = post(&app, "/api/auth/signup", creds).await;
            assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
            assert!(body.get("error").is_some(), "{body}");
        }
    }

    /// A malformed JSON body is 400 in the same `{error}` shape.
    #[tokio::test]
    async fn signup_rejects_malformed_json() {
        let app = app(
            Some(Arc::new(MemoryAccountStore::new())),
            Some(Arc::new(MemorySessionStore::new())),
        );
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/signup")
                    .header("content-type", "application/json")
                    .body(Body::from("{not json"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::BAD_REQUEST);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let body: Value = serde_json::from_slice(&bytes).expect("error body is JSON");
        assert!(body["error"].is_string(), "{body}");
        // A missing field is the same 400 {error} shape.
        let (status, body) = post(&app, "/api/auth/login", json!({"username": "neo"})).await;
        assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
        assert!(body["error"].is_string(), "{body}");
    }

    /// Login, any casing, returns a token the session store resolves (200).
    #[tokio::test]
    async fn login_returns_a_working_token() {
        let sessions = Arc::new(MemorySessionStore::new());
        let app = app(
            Some(Arc::new(MemoryAccountStore::new())),
            Some(sessions.clone()),
        );
        let creds = json!({"username": "Neo", "password": "hunter2hunter2"});
        post(&app, "/api/auth/signup", creds).await;
        let (status, body) = post(
            &app,
            "/api/auth/login",
            json!({"username": "NEO", "password": "hunter2hunter2"}),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::OK);
        assert_eq!(body["account"]["username"], "Neo");
        let token = body["token"].as_str().unwrap();
        let payload = sessions
            .account_for_token(token)
            .await
            .expect("token stored");
        assert_eq!(payload.username, "Neo");
    }

    /// Unknown user and wrong password are indistinguishable (401, same body).
    #[tokio::test]
    async fn login_hides_unknown_users() {
        let app = app(
            Some(Arc::new(MemoryAccountStore::new())),
            Some(Arc::new(MemorySessionStore::new())),
        );
        post(
            &app,
            "/api/auth/signup",
            json!({"username": "neo", "password": "hunter2hunter2"}),
        )
        .await;
        let unknown = post(
            &app,
            "/api/auth/login",
            json!({"username": "ghost", "password": "hunter2hunter2"}),
        )
        .await;
        let wrong = post(
            &app,
            "/api/auth/login",
            json!({"username": "neo", "password": "hunter2wrong"}),
        )
        .await;
        assert_eq!(unknown.0, axum::http::StatusCode::UNAUTHORIZED);
        assert_eq!(unknown, wrong);
    }

    /// Login returns a working token; logout invalidates it (204). A missing
    /// Authorization header is a 204 no-op.
    #[tokio::test]
    async fn logout_invalidates_token() {
        let sessions = Arc::new(MemorySessionStore::new());
        let app = app(
            Some(Arc::new(MemoryAccountStore::new())),
            Some(sessions.clone()),
        );
        let (_, body) = post(
            &app,
            "/api/auth/signup",
            json!({"username": "neo", "password": "hunter2hunter2"}),
        )
        .await;
        let token = body["token"].as_str().unwrap().to_string();
        assert!(sessions.account_for_token(&token).await.is_some());

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/logout")
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::NO_CONTENT);
        assert!(sessions.account_for_token(&token).await.is_none());

        let no_header = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/logout")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(no_header.status(), axum::http::StatusCode::NO_CONTENT);
    }

    /// Without stores the endpoints are 503 and logout still no-ops (204).
    #[tokio::test]
    async fn endpoints_unavailable_without_stores() {
        let app = app(None, None);
        let (status, _) = post(
            &app,
            "/api/auth/signup",
            json!({"username": "neo", "password": "hunter2hunter2"}),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::SERVICE_UNAVAILABLE);
        let (status, _) = post(
            &app,
            "/api/auth/login",
            json!({"username": "neo", "password": "hunter2hunter2"}),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::SERVICE_UNAVAILABLE);
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/logout")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::NO_CONTENT);
    }
}
