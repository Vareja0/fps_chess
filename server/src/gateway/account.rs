//! Account settings (plan account-settings D2, D10): change the password,
//! **Log out everywhere**, **Account deletion**; Bearer session token, as `/api/me`.

use std::sync::Arc;

use axum::{
    extract::{rejection::JsonRejection, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    gateway::auth::bearer,
    services::{
        accounts::{AccountStore, DeleteError, PasswordChangeError},
        session_tokens::SessionStore,
    },
    AppState,
};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/me/password", post(change_password))
        .route("/api/me/logout-all", post(logout_all))
        .route("/api/me", delete(delete_account))
}

/// A route's answer: an error body, or none (a 204).
struct Reply(StatusCode, Option<Value>);

impl IntoResponse for Reply {
    fn into_response(self) -> Response {
        match self.1 {
            Some(body) => (self.0, Json(body)).into_response(),
            None => self.0.into_response(),
        }
    }
}

fn error(status: StatusCode, message: &str) -> Reply {
    Reply(status, Some(json!({ "error": message })))
}

fn unavailable() -> Reply {
    error(StatusCode::SERVICE_UNAVAILABLE, "accounts are unavailable")
}

fn not_logged_in() -> Reply {
    error(StatusCode::UNAUTHORIZED, "not logged in")
}

fn wrong_password() -> Reply {
    error(StatusCode::FORBIDDEN, "wrong password")
}

fn done() -> Reply {
    Reply(StatusCode::NO_CONTENT, None)
}

/// The caller of an account route (D10): both stores, the token, its account.
struct Caller<'a> {
    accounts: &'a Arc<dyn AccountStore>,
    sessions: &'a Arc<dyn SessionStore>,
    account: Uuid,
    token: &'a str,
}

/// Steps 1–2 of D2: the stores (503), then a token whose account still exists (401).
async fn caller<'a>(state: &'a AppState, headers: &'a HeaderMap) -> Result<Caller<'a>, Reply> {
    let (Some(accounts), Some(sessions)) = (&state.accounts, &state.sessions) else {
        return Err(unavailable());
    };
    let token = bearer(headers).ok_or_else(not_logged_in)?;
    let session = sessions
        .account_for_token(token)
        .await
        .ok_or_else(not_logged_in)?;
    match accounts.profile(session.account_id).await {
        Ok(Some(_)) => Ok(Caller {
            accounts,
            sessions,
            account: session.account_id,
            token,
        }),
        Ok(None) => Err(not_logged_in()),
        Err(_) => Err(unavailable()),
    }
}

/// Step 3 of D2: every JSON rejection is a 400, as signup's.
fn parse<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, Reply> {
    body.map(|Json(value)| value)
        .map_err(|e| error(StatusCode::BAD_REQUEST, &format!("bad request: {e}")))
}

#[derive(Deserialize)]
struct PasswordChange {
    current: String,
    new: String,
}

/// `POST /api/me/password` (D3): the other devices are logged out, the caller stays.
async fn change_password(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Result<Json<PasswordChange>, JsonRejection>,
) -> Reply {
    let me = match caller(&state, &headers).await {
        Ok(me) => me,
        Err(reply) => return reply,
    };
    let change = match parse(body) {
        Ok(change) => change,
        Err(reply) => return reply,
    };
    match me
        .accounts
        .change_password(me.account, &change.current, &change.new)
        .await
    {
        Ok(()) => {}
        Err(PasswordChangeError::NoAccount) => return not_logged_in(),
        Err(PasswordChangeError::WrongPassword) => return wrong_password(),
        Err(PasswordChangeError::InvalidPassword) => {
            return error(StatusCode::BAD_REQUEST, "password must be 8-128 characters")
        }
        Err(PasswordChangeError::Unavailable) => return unavailable(),
    }
    match me.sessions.delete_others(me.account, me.token).await {
        Ok(()) => done(),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "password changed, but other devices could not be logged out",
        ),
    }
}

/// `POST /api/me/logout-all` (D5): every token of the account, the caller's too.
async fn logout_all(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Reply {
    let me = match caller(&state, &headers).await {
        Ok(me) => me,
        Err(reply) => return reply,
    };
    match me.sessions.delete_all(me.account).await {
        Ok(()) => done(),
        Err(_) => unavailable(),
    }
}

#[derive(Deserialize)]
struct Confirm {
    password: String,
}

/// `DELETE /api/me` (D6): the account goes, then its tokens; a failed
/// revocation is logged, the deletion stands.
async fn delete_account(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Result<Json<Confirm>, JsonRejection>,
) -> Reply {
    let me = match caller(&state, &headers).await {
        Ok(me) => me,
        Err(reply) => return reply,
    };
    let confirm = match parse(body) {
        Ok(confirm) => confirm,
        Err(reply) => return reply,
    };
    match me.accounts.delete(me.account, &confirm.password).await {
        Ok(()) => {}
        Err(DeleteError::NoAccount) => return not_logged_in(),
        Err(DeleteError::WrongPassword) => return wrong_password(),
        Err(DeleteError::Unavailable) => return unavailable(),
    }
    if me.sessions.delete_all(me.account).await.is_err() {
        tracing::warn!(account = %me.account, "account deleted, its session tokens not all revoked");
    }
    done()
}

#[cfg(test)]
mod tests {
    use std::sync::{atomic::Ordering, Arc};

    use axum::{body::Body, http::Request, http::StatusCode, Router};
    use serde_json::{json, Value};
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

    /// Neo (password `hunter2hunter2`) with two session tokens: the caller's and another device's.
    struct Neo {
        accounts: Arc<MemoryAccountStore>,
        sessions: Arc<MemorySessionStore>,
        id: Uuid,
        mine: String,
        other: String,
    }

    async fn neo() -> Neo {
        let accounts = Arc::new(MemoryAccountStore::new());
        let (account, summary) = accounts.create("Neo", "hunter2hunter2").await.unwrap();
        let sessions = Arc::new(MemorySessionStore::new());
        let payload = SessionPayload {
            account_id: account.id,
            username: account.username,
            summary,
        };
        let mine = sessions.create(&payload).await.unwrap();
        let other = sessions.create(&payload).await.unwrap();
        Neo {
            accounts,
            sessions,
            id: account.id,
            mine,
            other,
        }
    }

    impl Neo {
        fn app(&self) -> Router {
            app(Some(self.accounts.clone()), Some(self.sessions.clone()))
        }
        async fn valid(&self, token: &str) -> bool {
            self.sessions.account_for_token(token).await.is_some()
        }
    }

    /// One request; `body` is sent as JSON (with its content type) when given.
    async fn call(
        app: &Router,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<&str>,
    ) -> (StatusCode, Value) {
        call_raw(app, method, uri, token, body, true).await
    }

    async fn call_raw(
        app: &Router,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<&str>,
        content_type: bool,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        if body.is_some() && content_type {
            request = request.header("content-type", "application/json");
        }
        let body = body
            .map(|b| Body::from(b.to_owned()))
            .unwrap_or_else(Body::empty);
        let response = app
            .clone()
            .oneshot(request.body(body).unwrap())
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

    const PASSWORD: &str = "/api/me/password";
    const LOGOUT_ALL: &str = "/api/me/logout-all";
    const CHANGE: &str = r#"{"current":"hunter2hunter2","new":"newpass12"}"#;

    fn error(message: &str) -> Value {
        json!({ "error": message })
    }

    /// E1: the caller stays logged in, the other device does not, the new password logs in.
    #[tokio::test]
    async fn changing_the_password_logs_out_the_other_devices() {
        let neo = neo().await;
        let app = neo.app();
        assert_eq!(
            call(&app, "POST", PASSWORD, Some(&neo.mine), Some(CHANGE))
                .await
                .0,
            StatusCode::NO_CONTENT
        );
        assert!(neo.valid(&neo.mine).await);
        assert!(!neo.valid(&neo.other).await);
        assert_eq!(
            call(&app, "GET", "/api/me", Some(&neo.mine), None).await.0,
            StatusCode::OK
        );
        assert!(neo.accounts.verify_login("neo", "newpass12").await.is_ok());
    }

    /// E2: every token of the account goes, the caller's too.
    #[tokio::test]
    async fn logging_out_everywhere() {
        let neo = neo().await;
        let app = neo.app();
        assert_eq!(
            call(&app, "POST", LOGOUT_ALL, Some(&neo.mine), None)
                .await
                .0,
            StatusCode::NO_CONTENT
        );
        assert!(!neo.valid(&neo.mine).await);
        assert!(!neo.valid(&neo.other).await);
        assert_eq!(
            call(&app, "GET", "/api/me", Some(&neo.mine), None).await.0,
            StatusCode::UNAUTHORIZED
        );
    }

    /// E4 (password, logout-all): stores, then the token, then the body, then the password, then the new one.
    #[tokio::test]
    async fn refusals_in_order() {
        let neo = neo().await;
        let unavailable = (
            StatusCode::SERVICE_UNAVAILABLE,
            error("accounts are unavailable"),
        );
        let sessions: Arc<dyn SessionStore> = neo.sessions.clone();
        for (method, uri, body) in [("POST", PASSWORD, Some(CHANGE)), ("POST", LOGOUT_ALL, None)] {
            let no_accounts = app(None, Some(sessions.clone()));
            assert_eq!(
                call(&no_accounts, method, uri, None, body).await,
                unavailable,
                "{uri}: stores first"
            );
            let no_sessions = app(Some(neo.accounts.clone()), None);
            assert_eq!(
                call(&no_sessions, method, uri, Some(&neo.mine), body).await,
                unavailable,
                "{uri}"
            );
            let app = neo.app();
            let not_logged_in = (StatusCode::UNAUTHORIZED, error("not logged in"));
            assert_eq!(
                call(&app, method, uri, None, body).await,
                not_logged_in,
                "{uri}"
            );
            assert_eq!(
                call(&app, method, uri, Some("nope"), body).await,
                not_logged_in,
                "{uri}"
            );
        }
        let app = neo.app();
        let mine = Some(neo.mine.as_str());
        for bad in ["not json", r#"{"current":"hunter2hunter2"}"#] {
            let (status, body) = call(&app, "POST", PASSWORD, mine, Some(bad)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
            assert!(
                body["error"].as_str().unwrap().starts_with("bad request: "),
                "{body}"
            );
        }
        let (status, _) = call_raw(&app, "POST", PASSWORD, mine, Some(CHANGE), false).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "no content-type");
        let wrong = r#"{"current":"wrong-pass","new":"short"}"#;
        assert_eq!(
            call(&app, "POST", PASSWORD, mine, Some(wrong)).await,
            (StatusCode::FORBIDDEN, error("wrong password"))
        );
        let short = r#"{"current":"hunter2hunter2","new":"short"}"#;
        assert_eq!(
            call(&app, "POST", PASSWORD, mine, Some(short)).await,
            (
                StatusCode::BAD_REQUEST,
                error("password must be 8-128 characters")
            )
        );
        assert!(neo.valid(&neo.other).await, "nothing revoked by a refusal");
    }

    /// E4: a token whose account is gone is not logged in.
    #[tokio::test]
    async fn a_token_of_a_deleted_account_is_not_logged_in() {
        let neo = neo().await;
        neo.accounts.delete(neo.id, "hunter2hunter2").await.unwrap();
        let app = neo.app();
        for (uri, body) in [(PASSWORD, Some(CHANGE)), (LOGOUT_ALL, None)] {
            assert_eq!(
                call(&app, "POST", uri, Some(&neo.mine), body).await,
                (StatusCode::UNAUTHORIZED, error("not logged in")),
                "{uri}"
            );
        }
    }

    /// E5: a failing account store answers before any token is touched; a failed revocation is told.
    #[tokio::test]
    async fn store_failures() {
        let neo = neo().await;
        let failing = app(
            Some(Arc::new(FailingAccountStore)),
            Some(neo.sessions.clone()),
        );
        for (uri, body) in [(PASSWORD, Some(CHANGE)), (LOGOUT_ALL, None)] {
            assert_eq!(
                call(&failing, "POST", uri, Some(&neo.mine), body).await,
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    error("accounts are unavailable")
                ),
                "{uri}"
            );
        }
        assert!(neo.valid(&neo.other).await && neo.valid(&neo.mine).await);

        neo.sessions.fail_revocation.store(true, Ordering::SeqCst);
        let app = neo.app();
        assert_eq!(
            call(&app, "POST", PASSWORD, Some(&neo.mine), Some(CHANGE)).await,
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                error("password changed, but other devices could not be logged out")
            )
        );
        assert!(neo.accounts.verify_login("neo", "newpass12").await.is_ok());
        assert_eq!(
            call(&app, "POST", LOGOUT_ALL, Some(&neo.mine), None).await,
            (
                StatusCode::SERVICE_UNAVAILABLE,
                error("accounts are unavailable")
            )
        );
    }

    /// S3 (plan): the plain logout unindexes its token too. The memory store's
    /// index is the payload itself; Redis's `SREM` in `delete` is checked by hand.
    #[tokio::test]
    async fn a_logged_out_token_is_out_of_the_index() {
        let neo = neo().await;
        let app = neo.app();
        call(&app, "POST", "/api/auth/logout", Some(&neo.other), None).await;
        neo.sessions.delete_others(neo.id, &neo.mine).await.unwrap();
        assert!(neo.valid(&neo.mine).await);
        assert!(!neo.valid(&neo.other).await);
    }

    const DELETE: &str = r#"{"password":"hunter2hunter2"}"#;

    /// E3: the account and its tokens are gone; the name is free again.
    #[tokio::test]
    async fn deleting_the_account() {
        let neo = neo().await;
        let app = neo.app();
        assert_eq!(
            call(&app, "DELETE", "/api/me", Some(&neo.mine), Some(DELETE))
                .await
                .0,
            StatusCode::NO_CONTENT
        );
        assert!(!neo.valid(&neo.mine).await && !neo.valid(&neo.other).await);
        assert_eq!(neo.accounts.profile(neo.id).await.unwrap(), None);
        let login = r#"{"username":"neo","password":"hunter2hunter2"}"#;
        assert_eq!(
            call(&app, "POST", "/api/auth/login", None, Some(login))
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(&app, "POST", "/api/auth/signup", None, Some(login))
                .await
                .0,
            StatusCode::CREATED
        );
    }

    /// E4 (delete): the same order as the other routes.
    #[tokio::test]
    async fn delete_refusals_in_order() {
        let neo = neo().await;
        let sessions: Arc<dyn SessionStore> = neo.sessions.clone();
        assert_eq!(
            call(
                &app(None, Some(sessions)),
                "DELETE",
                "/api/me",
                None,
                Some(DELETE)
            )
            .await,
            (
                StatusCode::SERVICE_UNAVAILABLE,
                error("accounts are unavailable")
            )
        );
        let app = neo.app();
        assert_eq!(
            call(&app, "DELETE", "/api/me", None, Some(DELETE)).await,
            (StatusCode::UNAUTHORIZED, error("not logged in"))
        );
        let mine = Some(neo.mine.as_str());
        for bad in ["not json", "{}"] {
            let (status, body) = call(&app, "DELETE", "/api/me", mine, Some(bad)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
            assert!(
                body["error"].as_str().unwrap().starts_with("bad request: "),
                "{body}"
            );
        }
        assert_eq!(
            call_raw(&app, "DELETE", "/api/me", mine, Some(DELETE), false)
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            call(
                &app,
                "DELETE",
                "/api/me",
                mine,
                Some(r#"{"password":"wrong-pass"}"#)
            )
            .await,
            (StatusCode::FORBIDDEN, error("wrong password"))
        );
        assert!(neo.accounts.profile(neo.id).await.unwrap().is_some());
        assert!(neo.valid(&neo.other).await);
    }

    /// E5 (delete): a failing account store touches no token; a failed revocation still deletes.
    #[tokio::test]
    async fn delete_store_failures() {
        let neo = neo().await;
        let failing = app(
            Some(Arc::new(FailingAccountStore)),
            Some(neo.sessions.clone()),
        );
        assert_eq!(
            call(&failing, "DELETE", "/api/me", Some(&neo.mine), Some(DELETE)).await,
            (
                StatusCode::SERVICE_UNAVAILABLE,
                error("accounts are unavailable")
            )
        );
        assert!(neo.valid(&neo.other).await);
        neo.sessions.fail_revocation.store(true, Ordering::SeqCst);
        let app = neo.app();
        assert_eq!(
            call(&app, "DELETE", "/api/me", Some(&neo.mine), Some(DELETE))
                .await
                .0,
            StatusCode::NO_CONTENT
        );
        assert_eq!(neo.accounts.profile(neo.id).await.unwrap(), None);
        // The leftover token is not logged in anywhere account-scoped (D6).
        assert_eq!(
            call(&app, "GET", "/api/me", Some(&neo.mine), None).await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(&app, "POST", LOGOUT_ALL, Some(&neo.mine), None)
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
    }
}
