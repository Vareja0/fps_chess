//! `GET /api/invites/{code}` (plan invite-preview D1, D2): the **Invite
//! preview**, public. Mirrored by hand in `client/src/net/invites.ts`.

use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::Serialize;
use serde_json::json;

use crate::AppState;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/invites/{code}", get(preview))
}

/// The preview body (D1).
#[derive(Serialize)]
struct Preview {
    host: String,
    time_control: String,
}

/// An open invite's host and time control, or one 404 for everything else
/// (D2); never cached (D1).
async fn preview(State(state): State<Arc<AppState>>, Path(code): Path<String>) -> Response {
    let no_store = [(header::CACHE_CONTROL, "no-store")];
    match state.matchmaker.invite_preview(&code) {
        Some((host, tc)) => (
            StatusCode::OK,
            no_store,
            Json(Preview {
                host,
                time_control: tc.to_string(),
            }),
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            no_store,
            Json(json!({ "error": "invite not found" })),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::{
        body::Body,
        http::{Request, StatusCode},
        Router,
    };
    use serde_json::{json, Value};
    use tokio::sync::mpsc;
    use tower::ServiceExt;

    use crate::{
        game::SessionEvent,
        services::{auth, matchmaking::Matchmaker},
        storage::Storage,
        AppState,
    };

    fn state() -> Arc<AppState> {
        Arc::new(AppState {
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
        })
    }

    /// GET `uri`, optionally with a token: status, `Cache-Control`, body.
    async fn get(
        app: &Router,
        uri: &str,
        token: Option<&str>,
    ) -> (StatusCode, Option<String>, Value) {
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
        let cache = response
            .headers()
            .get("cache-control")
            .map(|v| v.to_str().unwrap().to_string());
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (
            status,
            cache,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// Host an invite for "alice" on 3+2; its code and the host's events.
    fn alice_hosts(state: &AppState) -> (String, mpsc::Receiver<SessionEvent>) {
        let (tx, rx) = mpsc::channel(8);
        let code = state
            .matchmaker
            .create_invite("h".into(), auth::guest("alice"), "3+2".parse().unwrap(), tx)
            .expect("not restarting");
        (code, rx)
    }

    // R1, R3
    #[tokio::test]
    async fn an_open_invite_shows_its_host_and_time_control_to_anyone() {
        let state = state();
        let (code, _host) = alice_hosts(&state);
        let app = crate::gateway::router(state, None);
        let expected = json!({"host": "alice", "time_control": "3+2"});
        let (status, cache, body) = get(&app, &format!("/api/invites/{code}"), None).await;
        assert_eq!(
            (status, cache.as_deref(), &body),
            (StatusCode::OK, Some("no-store"), &expected)
        );
        let (status, _, body) = get(&app, &format!("/api/invites/{code}"), Some("whatever")).await;
        assert_eq!((status, body), (StatusCode::OK, expected));
        let padded = format!("/api/invites/%20{}%20", code.to_lowercase());
        assert_eq!(get(&app, &padded, None).await.0, StatusCode::OK);
    }

    // R2
    #[tokio::test]
    async fn anything_else_is_one_404() {
        let state = state();
        let app = crate::gateway::router(state, None);
        for uri in ["/api/invites/ABCD2345", "/api/invites/abc"] {
            let (status, cache, body) = get(&app, uri, None).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
            assert_eq!(cache.as_deref(), Some("no-store"));
            assert_eq!(body, json!({"error": "invite not found"}));
        }
    }
}
