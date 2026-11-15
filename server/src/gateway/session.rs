//! One task per connected socket. Decodes `ClientMessage`, forwards to the
//! assigned match, and writes `ServerMessage`s back.

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use shared::protocol::{ClientMessage, ServerMessage};
use tokio::sync::mpsc;

use crate::{game::MatchCommand, services::auth, AppState};

/// Outbound queue depth per session. Snapshots dropped when full.
const OUTBOUND_BUFFER: usize = 64;

pub async fn run(socket: WebSocket, state: Arc<AppState>) {
    let session_id = uuid::Uuid::new_v4().to_string();
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::channel::<ServerMessage>(OUTBOUND_BUFFER);

    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            let Ok(text) = serde_json::to_string(&msg) else {
                continue;
            };
            if sink.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });

    let mut joined: Option<crate::game::MatchHandle> = None;

    while let Some(Ok(frame)) = stream.next().await {
        let text = match frame {
            Message::Text(t) => t,
            Message::Close(_) => break,
            _ => continue,
        };
        let msg = match serde_json::from_str::<ClientMessage>(text.as_str()) {
            Ok(m) => m,
            Err(e) => {
                let _ = tx
                    .send(ServerMessage::Error {
                        message: format!("bad message: {e}"),
                    })
                    .await;
                continue;
            }
        };

        match (msg, &joined) {
            (ClientMessage::Join { name }, None) => {
                let identity = auth::guest(&name);
                let handle = state.matchmaker.assign();
                let cmd = MatchCommand::Join {
                    session_id: session_id.clone(),
                    name: identity.display_name,
                    tx: tx.clone(),
                };
                if handle.send(cmd).await.is_ok() {
                    joined = Some(handle);
                }
            }
            (ClientMessage::Input(frame), Some(handle)) => {
                let _ = handle
                    .send(MatchCommand::Input {
                        session_id: session_id.clone(),
                        frame,
                    })
                    .await;
            }
            (ClientMessage::Ping { t }, _) => {
                let _ = tx.send(ServerMessage::Pong { t }).await;
            }
            (ClientMessage::Join { .. }, Some(_)) => {
                let _ = tx
                    .send(ServerMessage::Error {
                        message: "already joined".into(),
                    })
                    .await;
            }
            (ClientMessage::Input(_), None) => {}
        }
    }

    if let Some(handle) = joined {
        let _ = handle
            .send(MatchCommand::Leave {
                session_id: session_id.clone(),
            })
            .await;
    }
    writer.abort();
    tracing::debug!(%session_id, "session closed");
}
