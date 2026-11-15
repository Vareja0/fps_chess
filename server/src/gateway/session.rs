//! One task per connected socket. Decodes `ClientMessage`s, queues the
//! player for a match, forwards inputs to it, and writes `ServerMessage`s
//! back to the client.
//!
//! States: Idle (not queued) → Queued (after `Join`) → InMatch (after
//! `Assigned`). Each `Join` gets a fresh event channel, so nothing from an
//! earlier match can reach a later one.

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket};
use futures_util::{stream::SplitSink, SinkExt, StreamExt};
use shared::{
    protocol::{ClientMessage, ServerMessage},
    TICK_RATE_HZ,
};
use tokio::sync::mpsc;

use crate::{
    game::{MatchCommand, MatchHandle, SessionEvent},
    services::auth,
    AppState,
};

/// Event queue depth per session. Snapshots are dropped when full.
const EVENT_BUFFER: usize = 64;

enum State {
    Idle,
    Queued {
        events: mpsc::Receiver<SessionEvent>,
    },
    InMatch {
        events: mpsc::Receiver<SessionEvent>,
        handle: MatchHandle,
    },
}

impl State {
    /// Next event for this session; never resolves while Idle.
    async fn next_event(&mut self) -> Option<SessionEvent> {
        match self {
            State::Idle => std::future::pending().await,
            State::Queued { events } | State::InMatch { events, .. } => events.recv().await,
        }
    }
}

type Sink = SplitSink<WebSocket, Message>;

/// Write one message to the client. `false` if the socket is gone.
async fn send(sink: &mut Sink, msg: &ServerMessage) -> bool {
    let Ok(text) = serde_json::to_string(msg) else {
        return true;
    };
    sink.send(Message::Text(text.into())).await.is_ok()
}

pub async fn run(socket: WebSocket, state: Arc<AppState>) {
    let session_id = uuid::Uuid::new_v4().to_string();
    let (mut sink, mut stream) = socket.split();
    let mut session = State::Idle;

    loop {
        tokio::select! {
            frame = stream.next() => {
                let text = match frame {
                    Some(Ok(Message::Text(t))) => t,
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    Some(Ok(_)) => continue,
                };
                let msg = match serde_json::from_str::<ClientMessage>(text.as_str()) {
                    Ok(m) => m,
                    Err(e) => {
                        let err = ServerMessage::Error { message: format!("bad message: {e}") };
                        if !send(&mut sink, &err).await { break; }
                        continue;
                    }
                };
                let reply = match (msg, &session) {
                    (ClientMessage::Join { name }, State::Idle) => {
                        let welcome = ServerMessage::Welcome {
                            session_id: session_id.clone(),
                            tick_rate: TICK_RATE_HZ,
                        };
                        if !send(&mut sink, &welcome).await { break; }
                        let (tx, events) = mpsc::channel(EVENT_BUFFER);
                        session = State::Queued { events };
                        let name = auth::guest(&name).display_name;
                        state.matchmaker.join(session_id.clone(), name, tx);
                        None
                    }
                    (ClientMessage::Join { .. }, _) => Some(ServerMessage::Error {
                        message: "already joined".into(),
                    }),
                    (ClientMessage::Input(frame), State::InMatch { handle, .. }) => {
                        let cmd = MatchCommand::Input { session_id: session_id.clone(), frame };
                        if handle.send(cmd).await.is_err() {
                            // Match is gone without having told us.
                            session = State::Idle;
                            Some(match_vanished())
                        } else {
                            None
                        }
                    }
                    (ClientMessage::Input(_), _) => None,
                    // Forwarded to the match from slice 2a of #5.
                    (
                        ClientMessage::ProposeMove { .. }
                        | ClientMessage::OfferDraw
                        | ClientMessage::AcceptDraw
                        | ClientMessage::DeclineDraw
                        | ClientMessage::Resign,
                        _,
                    ) => None,
                    (ClientMessage::Ping { t }, _) => Some(ServerMessage::Pong { t }),
                };
                if let Some(reply) = reply {
                    if !send(&mut sink, &reply).await { break; }
                }
            }
            event = session.next_event() => match event {
                Some(SessionEvent::Assigned(handle)) => {
                    if let State::Queued { events } = std::mem::replace(&mut session, State::Idle) {
                        session = State::InMatch { events, handle };
                    }
                }
                Some(SessionEvent::ToClient(msg)) => {
                    let ended = matches!(msg, ServerMessage::MatchEnded { .. });
                    if !send(&mut sink, &msg).await { break; }
                    if ended {
                        // Drop the receiver: nothing from this match after MatchEnded.
                        session = State::Idle;
                    }
                }
                None => {
                    // All senders dropped without a MatchEnded reaching us.
                    let was_in_match = matches!(session, State::InMatch { .. });
                    session = State::Idle;
                    if was_in_match && !send(&mut sink, &match_vanished()).await { break; }
                }
            },
        }
    }

    match session {
        State::Queued { .. } => state.matchmaker.leave(&session_id),
        State::InMatch { handle, .. } => {
            let _ = handle
                .send(MatchCommand::Leave {
                    session_id: session_id.clone(),
                })
                .await;
        }
        State::Idle => {}
    }
    tracing::debug!(%session_id, "session closed");
}

/// What the client is told when its match disappears without a `MatchEnded`.
fn match_vanished() -> ServerMessage {
    // Winner becomes the session's own side once `Assigned` carries it (#5, slice 3).
    ServerMessage::MatchEnded {
        result: shared::chess::GameResult {
            winner: None,
            reason: shared::chess::ResultReason::OpponentLeft,
        },
    }
}
