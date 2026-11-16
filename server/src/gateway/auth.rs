//! REST auth endpoints (plan accounts D1): `POST /api/auth/{signup,login,logout}`.

use std::sync::Arc;

use axum::{
    extract::{rejection::JsonRejection, State},
    http::StatusCode,
    routing::post,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    services::{
        accounts::{AccountStore, CreateError, LoginError},
        session_tokens::{SessionPayload, SessionStore},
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

/// Both stores, borrowed from the app state.
type Stores<'a> = (&'a Arc<dyn AccountStore>, &'a Arc<dyn SessionStore>);

/// Both stores are required for anything but logout (D9).
fn stores(state: &AppState) -> Option<Stores<'_>> {
    match (&state.accounts, &state.sessions) {
        (Some(accounts), Some(sessions)) => Some((accounts, sessions)),
        _ => None,
    }
}

async fn signup(
    State(state): State<Arc<AppState>>,
    body: Result<Json<Credentials>, JsonRejection>,
) -> (StatusCode, Json<Value>) {
    let Json(credentials) = match body {
        Ok(parsed) => parsed,
        Err(e) => return error(StatusCode::BAD_REQUEST, &format!("bad request: {e}")),
    };
    let Some((accounts, sessions)) = stores(&state) else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "accounts are unavailable");
    };
    match accounts
        .create(&credentials.username, &credentials.password)
        .await
    {
        Ok((account, summary)) => {
            let token = sessions
                .create(&SessionPayload {
                    account_id: account.id,
                    username: account.username,
                    summary: summary.clone(),
                })
                .await;
            (
                StatusCode::CREATED,
                Json(json!({ "token": token, "account": summary })),
            )
        }
        Err(CreateError::InvalidUsername) => error(
            StatusCode::BAD_REQUEST,
            "invalid username: 3-20 characters of A-Z a-z 0-9 _ -",
        ),
        Err(CreateError::InvalidPassword) => error(
            StatusCode::BAD_REQUEST,
            "password must be at least 8 characters",
        ),
        Err(CreateError::UsernameTaken) => error(StatusCode::CONFLICT, "username is taken"),
        Err(CreateError::Unavailable) => {
            error(StatusCode::INTERNAL_SERVER_ERROR, "account creation failed")
        }
    }
}

async fn login(
    State(state): State<Arc<AppState>>,
    body: Result<Json<Credentials>, JsonRejection>,
) -> (StatusCode, Json<Value>) {
    let Json(credentials) = match body {
        Ok(parsed) => parsed,
        Err(e) => return error(StatusCode::BAD_REQUEST, &format!("bad request: {e}")),
    };
    let Some((accounts, sessions)) = stores(&state) else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "accounts are unavailable");
    };
    match accounts
        .verify_login(&credentials.username, &credentials.password)
        .await
    {
        Ok((account, summary)) => {
            let token = sessions
                .create(&SessionPayload {
                    account_id: account.id,
                    username: account.username,
                    summary: summary.clone(),
                })
                .await;
            (
                StatusCode::OK,
                Json(json!({ "token": token, "account": summary })),
            )
        }
        Err(LoginError::WrongCredentials) => {
            error(StatusCode::UNAUTHORIZED, "wrong username or password")
        }
        Err(LoginError::Unavailable) => {
            error(StatusCode::SERVICE_UNAVAILABLE, "accounts are unavailable")
        }
    }
}

/// Idempotent: unknown tokens, missing headers and malformed Authorization
/// values are all a 204 no-op (D1).
async fn logout(State(state): State<Arc<AppState>>, headers: axum::http::HeaderMap) -> StatusCode {
    let token = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    if let (Some(sessions), Some(token)) = (&state.sessions, token) {
        sessions.delete(token).await;
    }
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::{body::Body, http::Request, Router};
    use serde_json::{json, Value};
    use tower::ServiceExt;

    use crate::{
        services::{
            accounts::{AccountStore, MemoryAccountStore},
            matchmaking::Matchmaker,
            session_tokens::{MemorySessionStore, SessionStore},
        },
        storage::Storage,
        AppState,
    };

    fn app(
        accounts: Option<Arc<dyn AccountStore>>,
        sessions: Option<Arc<dyn SessionStore>>,
    ) -> Router {
        let state = Arc::new(AppState {
            matchmaker: Matchmaker::new(Storage::none()),
            storage: Storage::none(),
            accounts,
            sessions,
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
            json!({"username": "neo", "matches_played": 0, "matches_won": 0, "rating": 1200})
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
