//! Gateway: HTTP routes and WebSocket upgrade (axum). Owns no game state;
//! hands each socket to a session task.

use std::sync::Arc;

use axum::{
    extract::{State, WebSocketUpgrade},
    response::IntoResponse,
    routing::get,
    Router,
};
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use crate::AppState;

mod session;

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ws", get(ws_upgrade))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn health() -> &'static str {
    "ok"
}

async fn ws_upgrade(ws: WebSocketUpgrade, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| session::run(socket, state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{services::matchmaking::Matchmaker, storage::Storage};
    use futures_util::{SinkExt, StreamExt};
    use serde_json::{json, Value};
    use tokio::{
        net::{TcpListener, TcpStream},
        time::{timeout, Duration},
    };
    use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

    type Client = WebSocketStream<MaybeTlsStream<TcpStream>>;

    /// Serve the real router on a free local port; returns the WebSocket URL.
    async fn serve() -> String {
        let state = Arc::new(AppState {
            matchmaker: Matchmaker::new(),
            storage: Storage::none(),
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router(state)).await.unwrap() });
        format!("ws://{addr}/ws")
    }

    async fn connect(url: &str) -> Client {
        connect_async(url).await.expect("connect").0
    }

    async fn send(ws: &mut Client, msg: Value) {
        ws.send(Message::Text(msg.to_string().into()))
            .await
            .unwrap();
    }

    /// Next message, skipping snapshots; must be of type `ty`. Fails after 2 s.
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
                if v["type"] == "snapshot" {
                    continue;
                }
                assert_eq!(v["type"], ty, "unexpected message {v}");
                return v;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {ty}"))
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
}
