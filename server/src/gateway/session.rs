//! One task per connected socket. Decodes `ClientMessage`s, queues the
//! player for a match, forwards inputs to it, and writes `ServerMessage`s
//! back to the client.
//!
//! States: Idle (not queued) → Queued (after `Join`) or Rejoining (after
//! `Rejoin`, ADR-0006) → InMatch (after `Assigned`) → GameOver (after
//! `MatchEnded`, while the finished pairing may still rematch) →
//! LeavingGameOver (after Main menu or Play again, until the pairing has
//! closed) → Idle; a rematch's `Assigned` in either post-match state goes
//! back to InMatch on the same event channel (plan rematch D9). Each `Join` /
//! `Rejoin` gets a fresh event channel, so nothing from an earlier match can
//! reach a later one.

use std::{sync::Arc, time::Instant};

use axum::extract::ws::{close_code, CloseFrame, Message, WebSocket};
use futures_util::{stream::SplitSink, SinkExt, StreamExt};
use shared::{
    chess::{Color, GameResult, ResultReason},
    protocol::{AccountSummary, ClientMessage, InviteRejectReason, ServerMessage},
    ticks, wire, TICK_RATE_HZ,
};
use tokio::sync::mpsc;

use crate::{
    game::{
        practice::{self, PracticeCommand, PracticeHandle},
        MatchCommand, MatchHandle, SessionEvent,
    },
    metrics::LimitReason,
    services::{auth, matchmaking::InviteRefused},
    AppState,
};

use super::limits;

/// Event queue depth per session (≈ 2 s of snapshots, plan tick-60 D2).
/// Snapshots are dropped when full.
const EVENT_BUFFER: usize = ticks(2133) as usize;

/// A finished match the session still listens to: its pairing may rematch.
struct PostMatch {
    events: mpsc::Receiver<SessionEvent>,
    /// The finished match's task, now its rematch coordinator.
    handle: MatchHandle,
    /// `RematchAvailable` reached the client (and no close yet).
    available: bool,
}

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
    /// In a **Practice range** session (plan practice-range D12).
    Practicing {
        events: mpsc::Receiver<SessionEvent>,
        handle: PracticeHandle,
    },
    /// On the **Game over screen** (plan rematch D9).
    GameOver(PostMatch),
    /// Left the game over screen; waiting for the pairing to close, then
    /// `pending` (a Play-again `Join`, or a `Rejoin`) runs. A rematch's
    /// `Assigned` arriving first wins and drops `pending` (D9).
    LeavingGameOver {
        post: PostMatch,
        pending: Option<ClientMessage>,
    },
}

impl State {
    /// Next event for this session; never resolves while Idle.
    async fn next_event(&mut self) -> Option<SessionEvent> {
        match self {
            State::Idle => std::future::pending().await,
            State::Queued { events }
            | State::Rejoining { events }
            | State::InMatch { events, .. }
            | State::Practicing { events, .. }
            | State::GameOver(PostMatch { events, .. })
            | State::LeavingGameOver {
                post: PostMatch { events, .. },
                ..
            } => events.recv().await,
        }
    }
}

type Sink = SplitSink<WebSocket, Message>;

/// Write one message to the client. `false` if the socket is gone.
async fn send(sink: &mut Sink, msg: &ServerMessage) -> bool {
    let Some(frame) = server_frame(msg) else {
        return true;
    };
    write(sink, frame).await
}

/// One frame out, within `WRITE_TIMEOUT` (plan socket-limits D6c). `false`
/// if the socket is gone or stuck.
async fn write(sink: &mut Sink, frame: Message) -> bool {
    matches!(
        tokio::time::timeout(limits::WRITE_TIMEOUT, sink.send(frame)).await,
        Ok(Ok(()))
    )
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
    // Counted for the session's whole life (plan observability D4).
    let _socket = state.metrics.socket();
    let (sink, mut stream) = socket.split();
    // The gate counts in `std` time; the ping and the deadline are tokio timers.
    let mut gate = limits::SocketGate::new(&state.socket_limits, Instant::now());
    // Plan socket-limits D4: a protocol Ping every `ping_every`, the first
    // one `ping_every` after the start; silence ends at `deadline`.
    let (ping_every, idle_after) = (
        state.socket_limits.ping_every,
        state.socket_limits.idle_after,
    );
    let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + ping_every, ping_every);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut deadline = tokio::time::Instant::now() + idle_after;
    let mut session = Session {
        id: uuid::Uuid::new_v4().to_string(),
        app: state,
        sink,
        state: State::Idle,
    };
    // Plan server-restart D6: told at once if a restart is under way, else
    // when one begins.
    let mut restart = session.app.shutdown.subscribe();
    if restart.borrow_and_update().is_some() && !session.send_restarting().await {
        session.close().await;
        return;
    }
    loop {
        let alive = tokio::select! {
            frame = stream.next() => {
                let frame = match frame {
                    Some(Err(err)) => {
                        if limits::is_oversize(&err) {
                            session.app.metrics.socket_limited(LimitReason::Oversize);
                        }
                        break;
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(f)) => f,
                };
                // Any incoming frame, admitted or not, ends the silence (D6c).
                deadline = tokio::time::Instant::now() + idle_after;
                // Plan socket-limits D2, D3, D6b: a token per message.
                let kind = match &frame {
                    Message::Binary(_) => Some(limits::Kind::Input),
                    Message::Text(_) | Message::Ping(_) => Some(limits::Kind::Json),
                    _ => None,
                };
                let admit = kind.map_or(limits::Admit::Accept, |k| gate.admit(k, Instant::now()));
                match admit {
                    limits::Admit::Accept => {}
                    limits::Admit::Drop => {
                        session.app.metrics.socket_limited(LimitReason::Dropped);
                        continue;
                    }
                    limits::Admit::Close => {
                        session.app.metrics.socket_limited(LimitReason::Dropped);
                        session.app.metrics.socket_limited(LimitReason::Abuse);
                        session.close_frame(close_code::POLICY, "too many messages").await;
                        break;
                    }
                }
                match client_message(frame) {
                    Ok(Some(msg)) => session.on_message(msg).await,
                    Ok(None) => true,
                    Err(message) => session.send(&ServerMessage::Error { message }).await,
                }
            }
            event = session.state.next_event() => session.on_event(event).await,
            Ok(()) = restart.changed() => session.on_restart().await,
            _ = ping.tick() => write(&mut session.sink, Message::Ping(Default::default())).await,
            () = tokio::time::sleep_until(deadline) => {
                session.app.metrics.socket_limited(LimitReason::Idle);
                session.close_frame(close_code::AWAY, "idle").await;
                break;
            }
        };
        if !alive {
            break;
        }
    }
    session.close().await;
}

/// One socket's session: its id, where it writes and where it stands.
struct Session {
    id: String,
    app: Arc<AppState>,
    sink: Sink,
    state: State,
}

impl Session {
    async fn send(&mut self, msg: &ServerMessage) -> bool {
        send(&mut self.sink, msg).await
    }

    /// `server_restarting`, with the time left in the **Restart grace**.
    async fn send_restarting(&mut self) -> bool {
        let ends_in_ms = self.app.shutdown.deadline().map_or(0, |at| {
            at.saturating_duration_since(tokio::time::Instant::now())
                .as_millis()
        }) as u64;
        self.send(&ServerMessage::ServerRestarting { ends_in_ms })
            .await
    }

    /// A **Server restart** began (plan server-restart D6): tell the client;
    /// leave the queue or an open invite; end a practice. A match goes on.
    async fn on_restart(&mut self) -> bool {
        if !self.send_restarting().await {
            return false;
        }
        match &self.state {
            // `false`: a pairing made just before is on its way; stay for it.
            State::Queued { .. } if self.app.matchmaker.leave(&self.id) => {
                self.state = State::Idle;
                true
            }
            State::Practicing { handle, .. } => {
                handle.send(PracticeCommand::Leave).await;
                self.state = State::Idle;
                self.send(&ServerMessage::PracticeEnded).await
            }
            _ => true,
        }
    }

    /// Send a Close frame, best effort (plan socket-limits D3, D4).
    async fn close_frame(&mut self, code: u16, reason: &'static str) {
        let frame = CloseFrame {
            code,
            reason: reason.into(),
        };
        write(&mut self.sink, Message::Close(Some(frame))).await;
    }

    /// The `welcome` for this session.
    fn welcome(&self, account: Option<AccountSummary>) -> ServerMessage {
        ServerMessage::Welcome {
            session_id: self.id.clone(),
            tick_rate: TICK_RATE_HZ,
            account,
        }
    }

    /// A `Join`, `CreateInvite`, `JoinInvite` or `Rejoin` from Idle. `false`
    /// if the socket is gone.
    async fn begin(&mut self, msg: ClientMessage) -> bool {
        // Nothing new starts during a restart; a rejoin still does (D5).
        if self.app.shutdown.deadline().is_some() && !matches!(msg, ClientMessage::Rejoin { .. }) {
            return self.send_restarting().await;
        }
        match msg {
            ClientMessage::Join {
                name,
                token,
                time_control,
            } => match identify(&self.app, &name, token.as_deref()).await {
                None => self.send(&ServerMessage::AuthFailed).await,
                Some((who, account)) => {
                    if !self.send(&self.welcome(account)).await {
                        return false;
                    }
                    let (tx, events) = mpsc::channel(EVENT_BUFFER);
                    self.state = State::Queued { events };
                    self.app
                        .matchmaker
                        .join(self.id.clone(), who, time_control, tx);
                    true
                }
            },
            ClientMessage::PlayBot {
                name,
                token,
                time_control,
                difficulty,
            } => match identify(&self.app, &name, token.as_deref()).await {
                None => self.send(&ServerMessage::AuthFailed).await,
                Some((who, account)) => {
                    if !self.send(&self.welcome(account)).await {
                        return false;
                    }
                    // Waits for its `Assigned` like a queued seat (plan bot D11).
                    let (tx, events) = mpsc::channel(EVENT_BUFFER);
                    self.state = State::Queued { events };
                    self.app.matchmaker.start_bot_match(
                        self.id.clone(),
                        who,
                        time_control,
                        difficulty,
                        tx,
                    );
                    true
                }
            },
            ClientMessage::CreateInvite {
                name,
                token,
                time_control,
            } => match identify(&self.app, &name, token.as_deref()).await {
                None => self.send(&ServerMessage::AuthFailed).await,
                Some((who, account)) => {
                    if !self.send(&self.welcome(account)).await {
                        return false;
                    }
                    // Hosting waits like the queue (plan private-match D11).
                    let (tx, events) = mpsc::channel(EVENT_BUFFER);
                    self.state = State::Queued { events };
                    let code =
                        self.app
                            .matchmaker
                            .create_invite(self.id.clone(), who, time_control, tx);
                    match code {
                        Some(code) => self.send(&ServerMessage::InviteCreated { code }).await,
                        // A restart began meanwhile (plan server-restart D5).
                        None => {
                            self.state = State::Idle;
                            self.send_restarting().await
                        }
                    }
                }
            },
            ClientMessage::JoinInvite { name, token, code } => {
                match identify(&self.app, &name, token.as_deref()).await {
                    None => self.send(&ServerMessage::AuthFailed).await,
                    Some((who, account)) => {
                        let (tx, events) = mpsc::channel(EVENT_BUFFER);
                        match self
                            .app
                            .matchmaker
                            .join_invite(self.id.clone(), who, &code, tx)
                        {
                            Ok(()) => {
                                // Queued before `welcome`: if that send fails the
                                // receiver drops and the match sees us gone (D11).
                                self.state = State::Queued { events };
                                self.send(&self.welcome(account)).await
                            }
                            Err(refused) => {
                                let reason = match refused {
                                    InviteRefused::Unavailable => InviteRejectReason::Unavailable,
                                    InviteRefused::OwnInvite => InviteRejectReason::OwnInvite,
                                };
                                self.send(&ServerMessage::InviteRejected { reason }).await
                            }
                        }
                    }
                }
            }
            ClientMessage::StartPractice {
                name,
                token,
                piece,
                arena,
            } => {
                let Some((who, account)) = identify(&self.app, &name, token.as_deref()).await
                else {
                    return self.send(&ServerMessage::AuthFailed).await;
                };
                let pool = shared::arena::pool();
                let chosen = match &arena {
                    Some(wanted) => pool.into_iter().find(|a| &a.name == wanted),
                    None => {
                        use rand::seq::IteratorRandom;
                        pool.into_iter().choose(&mut rand::thread_rng())
                    }
                };
                let Some(arena) = chosen else {
                    return self
                        .send(&ServerMessage::Error {
                            message: "unknown arena".into(),
                        })
                        .await;
                };
                if !self.send(&self.welcome(account)).await {
                    return false;
                }
                let (tx, events) = mpsc::channel(EVENT_BUFFER);
                let handle =
                    practice::spawn(who.display_name, piece, arena, tx, self.app.metrics.clone());
                self.state = State::Practicing { events, handle };
                true
            }
            ClientMessage::Rejoin { token } => {
                let (tx, events) = mpsc::channel(EVENT_BUFFER);
                let cmd = MatchCommand::Rejoin {
                    token: token.clone(),
                    session_id: self.id.clone(),
                    tx,
                };
                let sent = match self.app.matchmaker.rejoin_handle(&token) {
                    Some(handle) => handle.send(cmd).await.is_ok(),
                    None => false,
                };
                if sent {
                    self.state = State::Rejoining { events };
                    true
                } else {
                    self.send(&ServerMessage::RejoinRejected).await
                }
            }
            _ => true,
        }
    }

    /// Leave the game over screen (D8): tell the pairing, if it may still
    /// rematch, and wait for it to close before `pending` runs. A failed
    /// send is not a close (D9): the events tell.
    async fn leave_game_over(&mut self, post: PostMatch, pending: Option<ClientMessage>) -> bool {
        if !post.available {
            // Nothing to withdraw: as before rematch existed.
            drop(post.events);
            self.state = State::Idle;
            return match pending {
                Some(msg) => self.begin(msg).await,
                None => true,
            };
        }
        let leave = MatchCommand::LeaveRematch {
            session_id: self.id.clone(),
        };
        let _ = post.handle.send(leave).await;
        self.state = State::LeavingGameOver { post, pending };
        true
    }

    /// A message from the client. `false` if the socket is gone.
    async fn on_message(&mut self, msg: ClientMessage) -> bool {
        let reply = match (msg, &mut self.state) {
            (
                msg @ (ClientMessage::Join { .. }
                | ClientMessage::CreateInvite { .. }
                | ClientMessage::JoinInvite { .. }
                | ClientMessage::StartPractice { .. }
                | ClientMessage::PlayBot { .. }
                | ClientMessage::Rejoin { .. }),
                State::Idle,
            ) => {
                return self.begin(msg).await;
            }
            // Play again (D8): leave rematch, then queue.
            (
                msg @ (ClientMessage::Join { .. }
                | ClientMessage::CreateInvite { .. }
                | ClientMessage::JoinInvite { .. }
                | ClientMessage::StartPractice { .. }
                | ClientMessage::PlayBot { .. }
                | ClientMessage::Rejoin { .. }),
                State::GameOver(_),
            ) => {
                let State::GameOver(post) = std::mem::replace(&mut self.state, State::Idle) else {
                    unreachable!("matched just above");
                };
                return self.leave_game_over(post, Some(msg)).await;
            }
            // Main menu, then a join from the menu before the close.
            (
                msg @ (ClientMessage::Join { .. }
                | ClientMessage::CreateInvite { .. }
                | ClientMessage::JoinInvite { .. }
                | ClientMessage::StartPractice { .. }
                | ClientMessage::PlayBot { .. }
                | ClientMessage::Rejoin { .. }),
                State::LeavingGameOver { pending, .. },
            ) if pending.is_none() => {
                *pending = Some(msg);
                None
            }
            (ClientMessage::LeaveRematch, State::GameOver(_)) => {
                let State::GameOver(post) = std::mem::replace(&mut self.state, State::Idle) else {
                    unreachable!("matched just above");
                };
                return self.leave_game_over(post, None).await;
            }
            (
                msg @ (ClientMessage::OfferRematch
                | ClientMessage::AcceptRematch
                | ClientMessage::DeclineRematch),
                State::GameOver(post),
            ) => {
                if let Some(cmd) = to_command(msg, &self.id) {
                    // A pairing that is gone says so through its events (D9).
                    let _ = post.handle.send(cmd).await;
                }
                None
            }
            (ClientMessage::LeaveQueue, State::Queued { .. }) => {
                // Only stand down when the seat was really removed:
                // a paired seat (leave -> false) gets its `Assigned`
                // next, and dropping it would ghost the match (D1).
                if self.app.matchmaker.leave(&self.id) {
                    self.state = State::Idle;
                }
                None
            }
            (ClientMessage::LeaveQueue, _) => Some(ServerMessage::Error {
                message: "not queued".into(),
            }),
            (
                ClientMessage::Join { .. }
                | ClientMessage::CreateInvite { .. }
                | ClientMessage::JoinInvite { .. }
                | ClientMessage::StartPractice { .. }
                | ClientMessage::PlayBot { .. }
                | ClientMessage::Rejoin { .. },
                _,
            ) => Some(ServerMessage::Error {
                message: "already joined".into(),
            }),
            (ClientMessage::Ping { t }, _) => Some(ServerMessage::Pong { t }),
            // The practice's own messages (plan practice-range D12).
            (ClientMessage::Input(frame), State::Practicing { handle, .. }) => {
                handle.send(PracticeCommand::Input(frame)).await;
                None
            }
            (ClientMessage::SetPracticeMode { mode }, State::Practicing { handle, .. }) => {
                handle.send(PracticeCommand::SetMode(mode)).await;
                None
            }
            (ClientMessage::LeavePractice, State::Practicing { handle, .. }) => {
                handle.send(PracticeCommand::Leave).await;
                self.state = State::Idle;
                Some(ServerMessage::PracticeEnded)
            }
            // Everything else is for the match; ignored outside one (D15).
            (msg, State::InMatch { handle, side, .. }) => {
                let side = *side;
                let gone = match to_command(msg, &self.id) {
                    Some(cmd) => handle.send(cmd).await.is_err(),
                    None => false,
                };
                if gone {
                    // Match is gone without having told us (D29).
                    self.state = State::Idle;
                    Some(match_vanished(side))
                } else {
                    None
                }
            }
            (_, _) => None,
        };
        match reply {
            Some(reply) => self.send(&reply).await,
            None => true,
        }
    }

    /// An event from the match or matchmaker (`None`: every sender is gone).
    /// `false` if the socket is gone.
    async fn on_event(&mut self, event: Option<SessionEvent>) -> bool {
        match event {
            Some(SessionEvent::Assigned(handle, side)) => {
                self.state = match std::mem::replace(&mut self.state, State::Idle) {
                    State::Queued { events } | State::Rejoining { events } => State::InMatch {
                        events,
                        handle,
                        side,
                    },
                    // The rematch started: it wins over leaving (D9).
                    State::GameOver(post) | State::LeavingGameOver { post, .. } => State::InMatch {
                        events: post.events,
                        handle,
                        side,
                    },
                    other => other,
                };
                true
            }
            Some(SessionEvent::Replaced) => {
                // Our seat was rejoined elsewhere (D20).
                self.state = State::Idle;
                let err = ServerMessage::Error {
                    message: "rejoined elsewhere".into(),
                };
                self.send(&err).await
            }
            Some(SessionEvent::ToClient(msg)) => self.forward(msg).await,
            // The practice task stopped (D12): say so, back to Idle.
            None if matches!(self.state, State::Practicing { .. }) => {
                self.state = State::Idle;
                self.send(&ServerMessage::PracticeEnded).await
            }
            None => self.exhausted().await,
        }
    }

    /// A match message to the client, and what it changes here.
    async fn forward(&mut self, msg: ServerMessage) -> bool {
        if let (ServerMessage::MatchStarted { rejoin_token, .. }, State::InMatch { handle, .. }) =
            (&msg, &self.state)
        {
            // Every start, rematches too, so its token can rejoin (D13).
            self.app
                .matchmaker
                .register_rejoin(rejoin_token.clone(), handle);
        }
        if !self.send(&msg).await {
            return false;
        }
        match msg {
            ServerMessage::MatchEnded { .. } => {
                // Keep listening: the finished pairing may offer a rematch.
                self.state = match std::mem::replace(&mut self.state, State::Idle) {
                    State::InMatch { events, handle, .. } => State::GameOver(PostMatch {
                        events,
                        handle,
                        available: false,
                    }),
                    _ => State::Idle,
                };
                true
            }
            ServerMessage::RejoinRejected => {
                self.state = State::Idle;
                true
            }
            // The hosted invite ran out (plan private-match D11): no
            // `Assigned` can follow, so stop waiting.
            ServerMessage::InviteExpired => {
                if matches!(self.state, State::Queued { .. }) {
                    self.state = State::Idle;
                }
                true
            }
            ServerMessage::RematchAvailable => {
                if let State::GameOver(post) | State::LeavingGameOver { post, .. } = &mut self.state
                {
                    post.available = true;
                }
                true
            }
            ServerMessage::RematchClosed => self.pairing_closed().await,
            _ => true,
        }
    }

    /// The finished pairing closed: back to Idle, then a pending join runs.
    async fn pairing_closed(&mut self) -> bool {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::LeavingGameOver {
                pending: Some(msg), ..
            } => self.begin(msg).await,
            State::GameOver(_) | State::LeavingGameOver { .. } => true,
            other => {
                self.state = other;
                true
            }
        }
    }

    /// Every sender of our events is gone without a last word.
    async fn exhausted(&mut self) -> bool {
        let reply = match std::mem::replace(&mut self.state, State::Idle) {
            // The match still runs: our seat went to another
            // session and its `Replaced` was lost (D27).
            State::InMatch { handle, .. } if !handle.is_closed() => Some(ServerMessage::Error {
                message: "rejoined elsewhere".into(),
            }),
            State::InMatch { side, .. } => Some(match_vanished(side)),
            State::Rejoining { .. } => Some(ServerMessage::RejoinRejected),
            // The pairing closed without its `RematchClosed` reaching us:
            // say it locally, so no stale control survives (D9).
            state @ (State::GameOver(_) | State::LeavingGameOver { .. }) => {
                let (post, pending) = match state {
                    State::GameOver(post) => (post, None),
                    State::LeavingGameOver { post, pending } => (post, pending),
                    _ => unreachable!("matched just above"),
                };
                if post.available && !self.send(&ServerMessage::RematchClosed).await {
                    return false;
                }
                return match pending {
                    Some(msg) => self.begin(msg).await,
                    None => true,
                };
            }
            State::Queued { .. } | State::Practicing { .. } | State::Idle => None,
        };
        match reply {
            Some(reply) => self.send(&reply).await,
            None => true,
        }
    }

    /// The socket closed: give up whatever the session held.
    async fn close(self) {
        match self.state {
            State::Queued { .. } => {
                self.app.matchmaker.leave(&self.id);
            }
            State::InMatch { handle, .. } => {
                let _ = handle
                    .send(MatchCommand::Leave {
                        session_id: self.id.clone(),
                    })
                    .await;
            }
            // Drain what is already queued first (D9): a rematch accepted
            // just before the close has queued its `Assigned`, and that new
            // seat is left properly instead of stranded.
            State::GameOver(mut post) | State::LeavingGameOver { mut post, .. } => {
                let mut newest = None;
                while let Ok(event) = post.events.try_recv() {
                    if let SessionEvent::Assigned(handle, _) = event {
                        newest = Some(handle);
                    }
                }
                let session_id = self.id.clone();
                let _ = match newest {
                    Some(handle) => handle.send(MatchCommand::Leave { session_id }).await,
                    None => {
                        post.handle
                            .send(MatchCommand::LeaveRematch { session_id })
                            .await
                    }
                };
            }
            // Dropping the handle stops the practice task (D12).
            State::Idle | State::Rejoining { .. } | State::Practicing { .. } => {}
        }
        tracing::debug!(session_id = %self.id, "session closed");
    }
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
        ClientMessage::OfferRematch => Some(MatchCommand::OfferRematch { session_id }),
        ClientMessage::AcceptRematch => Some(MatchCommand::AcceptRematch { session_id }),
        ClientMessage::DeclineRematch => Some(MatchCommand::DeclineRematch { session_id }),
        ClientMessage::LeaveRematch => Some(MatchCommand::LeaveRematch { session_id }),
        ClientMessage::Join { .. }
        | ClientMessage::CreateInvite { .. }
        | ClientMessage::JoinInvite { .. }
        | ClientMessage::StartPractice { .. }
        | ClientMessage::PlayBot { .. }
        | ClientMessage::SetPracticeMode { .. }
        | ClientMessage::LeavePractice
        | ClientMessage::Ping { .. }
        | ClientMessage::Rejoin { .. }
        | ClientMessage::LeaveQueue => None,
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
