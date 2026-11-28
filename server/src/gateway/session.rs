//! One task per connected socket. Decodes `ClientMessage`s, queues the
//! player for a match, forwards inputs to it, and writes `ServerMessage`s
//! back to the client.
//!
//! States: Idle (not queued) → Queued (after `Join`) or Rejoining (after
//! `Rejoin`, ADR-0006) → InMatch (after `Assigned`). Each `Join` / `Rejoin`
//! gets a fresh event channel, so nothing from an earlier match can reach a
//! later one.

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket};
use futures_util::{stream::SplitSink, SinkExt, StreamExt};
use shared::{
    chess::{Color, GameResult, ResultReason},
    protocol::{AccountSummary, ClientMessage, ServerMessage},
    ticks, wire, TICK_RATE_HZ,
};
use tokio::sync::mpsc;

use crate::{
    game::{MatchCommand, MatchHandle, SessionEvent},
    services::auth,
    AppState,
};

/// Event queue depth per session (≈ 2 s of snapshots, plan tick-60 D2).
/// Snapshots are dropped when full.
const EVENT_BUFFER: usize = ticks(2133) as usize;

enum State {
    Idle,
    Queued {
        events: mpsc::Receiver<SessionEvent>,
    },
    /// Asked a match to take back our seat; waiting for its answer.
    Rejoining {
        events: mpsc::Receiver<SessionEvent>,
    },
    InMatch {
        events: mpsc::Receiver<SessionEvent>,
        handle: MatchHandle,
        side: Color,
    },
}

impl State {
    /// Next event for this session; never resolves while Idle.
    async fn next_event(&mut self) -> Option<SessionEvent> {
        match self {
            State::Idle => std::future::pending().await,
            State::Queued { events }
            | State::Rejoining { events }
            | State::InMatch { events, .. } => events.recv().await,
        }
    }
}

type Sink = SplitSink<WebSocket, Message>;

/// Write one message to the client. `false` if the socket is gone.
async fn send(sink: &mut Sink, msg: &ServerMessage) -> bool {
    let Some(frame) = server_frame(msg) else {
        return true;
    };
    sink.send(frame).await.is_ok()
}

/// How `msg` goes on the wire: a snapshot as a binary frame (plan
/// binary-wire D1, ADR-0010), falling back to JSON text when a value does not
/// fit the binary layout (D4); everything else as JSON text. `None` if it
/// cannot be serialised at all.
fn server_frame(msg: &ServerMessage) -> Option<Message> {
    if matches!(msg, ServerMessage::Snapshot { .. }) {
        match wire::encode_snapshot(msg) {
            Ok(bytes) => return Some(Message::Binary(bytes.into())),
            Err(e) => tracing::warn!("snapshot sent as JSON: {e:?}"),
        }
    }
    serde_json::to_string(msg)
        .ok()
        .map(|text| Message::Text(text.into()))
}

/// A client frame as a message: JSON text, or a binary input (D1). `Err`
/// carries the error to reply for bad JSON; a malformed binary frame is
/// dropped (`Ok(None)`, D6).
fn client_message(text_or_binary: Message) -> Result<Option<ClientMessage>, String> {
    match text_or_binary {
        Message::Text(text) => serde_json::from_str::<ClientMessage>(text.as_str())
            .map(Some)
            .map_err(|e| format!("bad message: {e}")),
        Message::Binary(bytes) => match wire::decode_input(&bytes) {
            Ok(frame) => Ok(Some(ClientMessage::Input(frame))),
            Err(e) => {
                tracing::debug!("dropped a binary frame: {e:?}");
                Ok(None)
            }
        },
        _ => Ok(None),
    }
}

pub async fn run(socket: WebSocket, state: Arc<AppState>) {
    let session_id = uuid::Uuid::new_v4().to_string();
    let (mut sink, mut stream) = socket.split();
    let mut session = State::Idle;

    loop {
        tokio::select! {
            frame = stream.next() => {
                let frame = match frame {
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    Some(Ok(f)) => f,
                };
                let msg = match client_message(frame) {
                    Ok(Some(m)) => m,
                    Ok(None) => continue,
                    Err(message) => {
                        let err = ServerMessage::Error { message };
                        if !send(&mut sink, &err).await { break; }
                        continue;
                    }
                };
                let reply = match (msg, &session) {
                    (ClientMessage::Join { name, token, time_control }, State::Idle) => {
                        match identify(&state, &name, token.as_deref()).await {
                            None => Some(ServerMessage::AuthFailed),
                            Some((who, account)) => {
                                let welcome = ServerMessage::Welcome {
                                    session_id: session_id.clone(),
                                    tick_rate: TICK_RATE_HZ,
                                    account,
                                };
                                if !send(&mut sink, &welcome).await { break; }
                                let (tx, events) = mpsc::channel(EVENT_BUFFER);
                                session = State::Queued { events };
                                state.matchmaker.join(session_id.clone(), who, time_control, tx);
                                None
                            }
                        }
                    }
                    (ClientMessage::Rejoin { token }, State::Idle) => {
                        let (tx, events) = mpsc::channel(EVENT_BUFFER);
                        let cmd = MatchCommand::Rejoin {
                            token: token.clone(),
                            session_id: session_id.clone(),
                            tx,
                        };
                        let sent = match state.matchmaker.rejoin_handle(&token) {
                            Some(handle) => handle.send(cmd).await.is_ok(),
                            None => false,
                        };
                        if sent {
                            session = State::Rejoining { events };
                            None
                        } else {
                            Some(ServerMessage::RejoinRejected)
                        }
                    }
                    (ClientMessage::LeaveQueue, State::Queued { .. }) => {
                        // Only stand down when the seat was really removed:
                        // a paired seat (leave -> false) gets its `Assigned`
                        // next, and dropping it would ghost the match (D1).
                        if state.matchmaker.leave(&session_id) {
                            session = State::Idle;
                        }
                        None
                    }
                    (ClientMessage::LeaveQueue, _) => Some(ServerMessage::Error {
                        message: "not queued".into(),
                    }),
                    (ClientMessage::Join { .. } | ClientMessage::Rejoin { .. }, _) => {
                        Some(ServerMessage::Error {
                            message: "already joined".into(),
                        })
                    }
                    (ClientMessage::Ping { t }, _) => Some(ServerMessage::Pong { t }),
                    // Everything else is for the match; ignored outside one (D15).
                    (msg, State::InMatch { handle, side, .. }) => {
                        let side = *side;
                        let gone = match to_command(msg, &session_id) {
                            Some(cmd) => handle.send(cmd).await.is_err(),
                            None => false,
                        };
                        if gone {
                            // Match is gone without having told us (D29).
                            session = State::Idle;
                            Some(match_vanished(side))
                        } else {
                            None
                        }
                    }
                    (_, _) => None,
                };
                if let Some(reply) = reply {
                    if !send(&mut sink, &reply).await { break; }
                }
            }
            event = session.next_event() => match event {
                Some(SessionEvent::Assigned(handle, side)) => {
                    if let State::Queued { events } | State::Rejoining { events } =
                        std::mem::replace(&mut session, State::Idle)
                    {
                        session = State::InMatch { events, handle, side };
                    }
                }
                Some(SessionEvent::Replaced) => {
                    // Our seat was rejoined elsewhere (D20).
                    session = State::Idle;
                    let err = ServerMessage::Error { message: "rejoined elsewhere".into() };
                    if !send(&mut sink, &err).await { break; }
                }
                Some(SessionEvent::ToClient(msg)) => {
                    let ended = matches!(
                        msg,
                        ServerMessage::MatchEnded { .. } | ServerMessage::RejoinRejected
                    );
                    if !send(&mut sink, &msg).await { break; }
                    if ended {
                        // Drop the receiver: nothing from this match after MatchEnded.
                        session = State::Idle;
                    }
                }
                None => {
                    // All senders dropped without a MatchEnded reaching us.
                    let reply = match std::mem::replace(&mut session, State::Idle) {
                        // The match still runs: our seat went to another
                        // session and its `Replaced` was lost (D27).
                        State::InMatch { handle, .. } if !handle.is_closed() => {
                            Some(ServerMessage::Error { message: "rejoined elsewhere".into() })
                        }
                        State::InMatch { side, .. } => Some(match_vanished(side)),
                        State::Rejoining { .. } => Some(ServerMessage::RejoinRejected),
                        State::Queued { .. } | State::Idle => None,
                    };
                    if let Some(reply) = reply {
                        if !send(&mut sink, &reply).await { break; }
                    }
                }
            },
        }
    }

    match session {
        State::Queued { .. } => {
            state.matchmaker.leave(&session_id);
        }
        State::InMatch { handle, .. } => {
            let _ = handle
                .send(MatchCommand::Leave {
                    session_id: session_id.clone(),
                })
                .await;
        }
        State::Idle | State::Rejoining { .. } => {}
    }
    tracing::debug!(%session_id, "session closed");
}

/// A join's identity plus the account summary its `Welcome` carries.
type Joined = (auth::Identity, Option<AccountSummary>);

/// Who a `Join` plays as, with the account summary its `Welcome` echoes
/// (plan accounts D2, D10). No token: a guest named `name`. A token: the
/// account it names, or `None` (→ `AuthFailed`) when the token is unknown
/// or there is no session store — never a silent guest downgrade.
async fn identify(state: &AppState, name: &str, token: Option<&str>) -> Option<Joined> {
    let Some(token) = token else {
        return Some((auth::guest(name), None));
    };
    let payload = state.sessions.as_ref()?.account_for_token(token).await?;
    Some((
        auth::account(payload.account_id, payload.username),
        Some(payload.summary),
    ))
}

/// What the client is told when its match disappears without a `MatchEnded`
/// (D19): it is still here, so it wins by the opponent leaving.
fn match_vanished(side: Color) -> ServerMessage {
    ServerMessage::MatchEnded {
        result: GameResult {
            winner: Some(side),
            reason: ResultReason::OpponentLeft,
        },
    }
}

/// The match command for a client message, if it is one for the match.
fn to_command(msg: ClientMessage, session_id: &str) -> Option<MatchCommand> {
    let session_id = session_id.to_string();
    match msg {
        ClientMessage::Input(frame) => Some(MatchCommand::Input { session_id, frame }),
        ClientMessage::ProposeMove { mv } => Some(MatchCommand::ProposeMove { session_id, mv }),
        ClientMessage::Resign => Some(MatchCommand::Resign { session_id }),
        ClientMessage::OfferDraw => Some(MatchCommand::OfferDraw { session_id }),
        ClientMessage::AcceptDraw => Some(MatchCommand::AcceptDraw { session_id }),
        ClientMessage::DeclineDraw => Some(MatchCommand::DeclineDraw { session_id }),
        ClientMessage::Join { .. }
        | ClientMessage::Ping { .. }
        | ClientMessage::Rejoin { .. }
        | ClientMessage::LeaveQueue
        | ClientMessage::OfferRematch
        | ClientMessage::AcceptRematch
        | ClientMessage::DeclineRematch
        | ClientMessage::LeaveRematch => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::protocol::ShotEvent;

    fn snapshot(shots: usize) -> ServerMessage {
        let shot = ShotEvent {
            shooter: 1,
            origin: [0.0; 3],
            dir: [0.0, 0.0, 1.0],
            hit: None,
            damage: 0,
            length: 1.0,
        };
        ServerMessage::Snapshot {
            tick: 1,
            ack_input_seq: 0,
            entities: vec![],
            shots: vec![shot; shots],
        }
    }

    #[test]
    fn s0_snapshots_go_binary_other_messages_and_oversized_snapshots_go_as_text() {
        assert!(matches!(
            server_frame(&snapshot(1)),
            Some(Message::Binary(_))
        ));
        assert!(matches!(
            server_frame(&ServerMessage::Pong { t: 1.0 }),
            Some(Message::Text(_))
        ));
        assert!(matches!(
            server_frame(&snapshot(256)),
            Some(Message::Text(_))
        ));
    }
}
