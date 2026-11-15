//! Game loop: one tokio task per match, fixed tick, ECS world (hecs).
//! Server is authoritative; clients only send inputs.
//!
//! A match has exactly two seats, white and black. On start it sends each
//! seat `Assigned` (the handle to talk back) and then `MatchStarted`, both
//! before the first snapshot.

use std::{
    collections::{HashMap, VecDeque},
    f32::consts::PI,
};

use shared::{
    chess::{Board, Color},
    protocol::{InputFrame, MatchEndReason, ServerMessage},
    TICK_DT, TICK_RATE_HZ,
};
use tokio::{
    sync::mpsc,
    time::{interval, Duration, MissedTickBehavior},
};

pub mod components;
mod systems;

use components::{ChessPiece, NetId, Player, Transform};

/// White starts behind rank 1 (-z) facing the board (+z, yaw PI).
const WHITE_SPAWN: ([f32; 3], f32) = ([0.0, 0.0, -20.0], PI);
/// Black starts behind rank 8 (+z) facing the board (-z, yaw 0).
const BLACK_SPAWN: ([f32; 3], f32) = ([0.0, 0.0, 20.0], 0.0);

/// Messages from sessions into a match task.
pub enum MatchCommand {
    Input {
        session_id: String,
        frame: InputFrame,
    },
    Leave {
        session_id: String,
    },
}

/// What a match (or the matchmaker) sends to a session.
pub enum SessionEvent {
    /// Forward this message to the client.
    ToClient(ServerMessage),
    /// You are in this match; send inputs to it.
    Assigned(MatchHandle),
}

/// A player taking one side of a match.
pub struct Seat {
    pub session_id: String,
    pub name: String,
    pub tx: mpsc::Sender<SessionEvent>,
}

/// Cheap, cloneable handle to a running match.
#[derive(Clone)]
pub struct MatchHandle {
    tx: mpsc::Sender<MatchCommand>,
}

impl MatchHandle {
    pub async fn send(
        &self,
        cmd: MatchCommand,
    ) -> Result<(), mpsc::error::SendError<MatchCommand>> {
        self.tx.send(cmd).await
    }

    /// The match task has stopped.
    pub fn is_closed(&self) -> bool {
        self.tx.is_closed()
    }
}

/// How long an ending match waits to deliver `MatchEnded` to a slow client.
const MATCH_ENDED_TIMEOUT: Duration = Duration::from_secs(1);

/// Max queued inputs per player; older ones are dropped.
const MAX_PENDING_INPUTS: usize = 32;

/// Per-seat bookkeeping that is not simulation state.
struct Client {
    side: Color,
    name: String,
    entity: hecs::Entity,
    net_id: u64,
    spawn: ([f32; 3], f32),
    tx: mpsc::Sender<SessionEvent>,
    pending: VecDeque<InputFrame>,
    ack_input_seq: u32,
}

pub struct Match {
    match_id: String,
    world: hecs::World,
    clients: HashMap<String, Client>,
    tick: u64,
    next_net_id: u64,
}

impl Match {
    pub fn new(match_id: String, white: Seat, black: Seat) -> Self {
        let mut m = Self {
            match_id,
            world: hecs::World::new(),
            clients: HashMap::new(),
            tick: 0,
            next_net_id: 1,
        };
        m.spawn_board(&Board::standard());
        m.seat(Color::White, white, WHITE_SPAWN);
        m.seat(Color::Black, black, BLACK_SPAWN);
        m
    }

    /// Start the match loop on its own task.
    pub fn spawn(self) -> MatchHandle {
        let (tx, rx) = mpsc::channel(1024);
        let handle = MatchHandle { tx };
        tokio::spawn(self.run(rx, handle.clone()));
        handle
    }

    fn alloc_net_id(&mut self) -> u64 {
        let id = self.next_net_id;
        self.next_net_id += 1;
        id
    }

    fn spawn_board(&mut self, board: &Board) {
        for (square, piece) in board.pieces() {
            let [x, z] = square.world_center();
            let id = self.alloc_net_id();
            self.world.spawn((
                NetId(id),
                Transform {
                    pos: [x, 0.0, z],
                    yaw: 0.0,
                },
                ChessPiece { piece, square },
            ));
        }
    }

    fn seat(&mut self, side: Color, seat: Seat, spawn: ([f32; 3], f32)) {
        let net_id = self.alloc_net_id();
        let entity = self.world.spawn((
            NetId(net_id),
            Transform {
                pos: spawn.0,
                yaw: spawn.1,
            },
            Player {
                name: seat.name.clone(),
                session_id: seat.session_id.clone(),
            },
        ));
        self.clients.insert(
            seat.session_id,
            Client {
                side,
                name: seat.name,
                entity,
                net_id,
                spawn,
                tx: seat.tx,
                pending: VecDeque::new(),
                ack_input_seq: 0,
            },
        );
    }

    /// Tell each seat it is in this match, before any snapshot. Returns
    /// the seats whose session is already gone.
    fn announce(&self, handle: MatchHandle) -> Vec<String> {
        let mut gone = Vec::new();
        for (session_id, client) in &self.clients {
            let opponent_name = self
                .clients
                .values()
                .find(|c| c.side != client.side)
                .map(|c| c.name.clone())
                .unwrap_or_default();
            // Each Join gets a fresh, empty channel, so these two cannot hit
            // `Full`; only `Closed` (session gone) is possible here.
            let assigned = client.tx.try_send(SessionEvent::Assigned(handle.clone()));
            let started = client
                .tx
                .try_send(SessionEvent::ToClient(ServerMessage::MatchStarted {
                    match_id: self.match_id.clone(),
                    side: client.side,
                    opponent_name,
                    entity_id: client.net_id,
                    spawn_pos: client.spawn.0,
                    spawn_yaw: client.spawn.1,
                }));
            if is_gone(&assigned) || is_gone(&started) {
                gone.push(session_id.clone());
            }
        }
        gone
    }

    /// Remove players who left. `false` = the match is over.
    fn remove_players(&mut self, gone: Vec<String>) -> bool {
        let mut someone_left = false;
        for session_id in gone {
            if let Some(c) = self.clients.remove(&session_id) {
                let _ = self.world.despawn(c.entity);
                someone_left = true;
            }
        }
        !someone_left
    }

    async fn run(mut self, mut rx: mpsc::Receiver<MatchCommand>, handle: MatchHandle) {
        let gone = self.announce(handle);
        if !self.remove_players(gone) {
            self.finish().await;
            return;
        }
        let mut ticker = interval(Duration::from_secs_f32(1.0 / TICK_RATE_HZ as f32));
        ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            let running = tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(cmd) => self.handle(cmd),
                    None => false,
                },
                _ = ticker.tick() => {
                    let gone = self.step();
                    self.remove_players(gone)
                }
            };
            if !running {
                break;
            }
        }
        self.finish().await;
        tracing::debug!(match_id = %self.match_id, "match stopped");
    }

    /// Tell whoever is still seated that the match is over. Unlike
    /// snapshots this waits for buffer space (bounded), so it is not lost.
    async fn finish(&mut self) {
        for client in self.clients.values() {
            let ended = SessionEvent::ToClient(ServerMessage::MatchEnded {
                reason: MatchEndReason::OpponentLeft,
            });
            let _ = tokio::time::timeout(MATCH_ENDED_TIMEOUT, client.tx.send(ended)).await;
        }
    }

    /// Apply one command. `false` = the match is over.
    fn handle(&mut self, cmd: MatchCommand) -> bool {
        match cmd {
            MatchCommand::Input { session_id, frame } => {
                if let Some(c) = self.clients.get_mut(&session_id) {
                    if frame.seq > c.ack_input_seq && c.pending.len() < MAX_PENDING_INPUTS {
                        c.pending.push_back(frame);
                    }
                }
            }
            MatchCommand::Leave { session_id } => return self.remove_players(vec![session_id]),
        }
        true
    }

    /// One fixed simulation tick, then a snapshot to every client. Returns
    /// the seats whose session is gone.
    fn step(&mut self) -> Vec<String> {
        self.tick += 1;
        for client in self.clients.values_mut() {
            systems::apply_inputs(
                &mut self.world,
                client.entity,
                &mut client.pending,
                &mut client.ack_input_seq,
                TICK_DT,
            );
        }
        let entities = systems::snapshot(&self.world);
        let mut gone = Vec::new();
        for (session_id, client) in &self.clients {
            // A full queue (slow client) drops the snapshot; only a closed
            // one means the player has left.
            let sent = client
                .tx
                .try_send(SessionEvent::ToClient(ServerMessage::Snapshot {
                    tick: self.tick,
                    ack_input_seq: client.ack_input_seq,
                    entities: entities.clone(),
                }));
            if is_gone(&sent) {
                gone.push(session_id.clone());
            }
        }
        gone
    }
}

/// A send failed because the session is gone (not merely full).
fn is_gone<T>(result: &Result<(), mpsc::error::TrySendError<T>>) -> bool {
    matches!(result, Err(mpsc::error::TrySendError::Closed(_)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{
        chess::Color,
        protocol::{EntityKind, EntityState, MatchEndReason},
    };
    use std::f32::consts::PI;
    use tokio::time::timeout;

    fn seat(session_id: &str, name: &str) -> (Seat, mpsc::Receiver<SessionEvent>) {
        let (tx, rx) = mpsc::channel(64);
        let seat = Seat {
            session_id: session_id.into(),
            name: name.into(),
            tx,
        };
        (seat, rx)
    }

    /// Spawned match "m1": alice (session "w") white, bob (session "b") black.
    fn start() -> (
        MatchHandle,
        mpsc::Receiver<SessionEvent>,
        mpsc::Receiver<SessionEvent>,
    ) {
        let (white, rw) = seat("w", "alice");
        let (black, rb) = seat("b", "bob");
        (Match::new("m1".into(), white, black).spawn(), rw, rb)
    }

    async fn next_event(rx: &mut mpsc::Receiver<SessionEvent>) -> SessionEvent {
        timeout(Duration::from_secs(1), rx.recv())
            .await
            .expect("timed out waiting for an event")
            .expect("event channel closed")
    }

    struct Started {
        match_id: String,
        side: Color,
        opponent_name: String,
        entity_id: u64,
        spawn_pos: [f32; 3],
        spawn_yaw: f32,
    }

    /// Asserts the first two events are `Assigned` then `MatchStarted`.
    async fn expect_started(rx: &mut mpsc::Receiver<SessionEvent>) -> Started {
        assert!(
            matches!(next_event(rx).await, SessionEvent::Assigned(_)),
            "first event must be Assigned"
        );
        match next_event(rx).await {
            SessionEvent::ToClient(ServerMessage::MatchStarted {
                match_id,
                side,
                opponent_name,
                entity_id,
                spawn_pos,
                spawn_yaw,
            }) => Started {
                match_id,
                side,
                opponent_name,
                entity_id,
                spawn_pos,
                spawn_yaw,
            },
            _ => panic!("second event must be MatchStarted"),
        }
    }

    async fn next_snapshot(rx: &mut mpsc::Receiver<SessionEvent>) -> (u32, Vec<EntityState>) {
        loop {
            if let SessionEvent::ToClient(ServerMessage::Snapshot {
                ack_input_seq,
                entities,
                ..
            }) = next_event(rx).await
            {
                return (ack_input_seq, entities);
            }
        }
    }

    async fn snapshot_with_ack(
        rx: &mut mpsc::Receiver<SessionEvent>,
        ack: u32,
    ) -> Vec<EntityState> {
        loop {
            let (got, entities) = next_snapshot(rx).await;
            if got == ack {
                return entities;
            }
        }
    }

    fn entity(entities: &[EntityState], id: u64) -> &EntityState {
        entities
            .iter()
            .find(|e| e.id == id)
            .expect("entity in snapshot")
    }

    fn forward(seq: u32, yaw: f32) -> MatchCommand {
        MatchCommand::Input {
            session_id: "w".into(),
            frame: InputFrame {
                seq,
                move_x: 0.0,
                move_z: 1.0,
                yaw,
                pitch: 0.0,
                fire: false,
            },
        }
    }

    #[tokio::test]
    async fn players_spawn_behind_their_own_side_next_to_all_pieces() {
        let (_handle, mut rw, mut rb) = start();
        let white = expect_started(&mut rw).await;
        let black = expect_started(&mut rb).await;

        let (_, entities) = next_snapshot(&mut rw).await;
        let w = entity(&entities, white.entity_id);
        assert_eq!(w.pos, [0.0, 0.0, -20.0]);
        assert_eq!(w.yaw, PI);
        let b = entity(&entities, black.entity_id);
        assert_eq!(b.pos, [0.0, 0.0, 20.0]);
        assert_eq!(b.yaw, 0.0);
        let pieces = entities
            .iter()
            .filter(|e| matches!(e.kind, EntityKind::Piece { .. }))
            .count();
        assert_eq!(pieces, 32);
    }

    #[tokio::test]
    async fn each_player_is_told_side_opponent_and_spawn_before_any_snapshot() {
        let (_handle, mut rw, mut rb) = start();
        let white = expect_started(&mut rw).await;
        let black = expect_started(&mut rb).await;

        assert_eq!(white.match_id, "m1");
        assert_eq!(black.match_id, "m1");
        assert_eq!(white.side, Color::White);
        assert_eq!(black.side, Color::Black);
        assert_eq!(white.opponent_name, "bob");
        assert_eq!(black.opponent_name, "alice");
        assert_eq!(white.spawn_pos, [0.0, 0.0, -20.0]);
        assert_eq!(white.spawn_yaw, PI);
        assert_eq!(black.spawn_pos, [0.0, 0.0, 20.0]);
        assert_eq!(black.spawn_yaw, 0.0);
        assert_ne!(white.entity_id, black.entity_id);
        assert!(matches!(
            next_event(&mut rw).await,
            SessionEvent::ToClient(ServerMessage::Snapshot { .. })
        ));
    }

    #[tokio::test]
    async fn inputs_move_the_senders_player_and_advance_its_ack() {
        let (handle, mut rw, mut rb) = start();
        let white = expect_started(&mut rw).await;
        expect_started(&mut rb).await;

        // White faces +z (yaw PI); one tick forward = 8 units/s * 1/30 s.
        handle.send(forward(1, PI)).await.unwrap();
        let entities = snapshot_with_ack(&mut rw, 1).await;
        let pos = entity(&entities, white.entity_id).pos;
        assert!((pos[2] - (-20.0 + 8.0 / 30.0)).abs() < 1e-4, "got {pos:?}");
        assert!(pos[0].abs() < 1e-4, "got {pos:?}");
    }

    #[tokio::test]
    async fn inputs_with_an_already_applied_seq_are_ignored() {
        let (handle, mut rw, mut rb) = start();
        let white = expect_started(&mut rw).await;
        expect_started(&mut rb).await;

        handle.send(forward(5, PI)).await.unwrap();
        let before = entity(&snapshot_with_ack(&mut rw, 5).await, white.entity_id).pos;
        handle.send(forward(3, PI)).await.unwrap();
        for _ in 0..3 {
            let (ack, entities) = next_snapshot(&mut rw).await;
            assert_eq!(ack, 5);
            assert_eq!(entity(&entities, white.entity_id).pos, before);
        }
    }

    #[tokio::test]
    async fn inputs_from_a_session_not_in_the_match_are_ignored() {
        let (handle, mut rw, mut rb) = start();
        let white = expect_started(&mut rw).await;
        let black = expect_started(&mut rb).await;

        let MatchCommand::Input { frame, .. } = forward(1, PI) else {
            unreachable!()
        };
        handle
            .send(MatchCommand::Input {
                session_id: "stranger".into(),
                frame,
            })
            .await
            .unwrap();
        for _ in 0..3 {
            let (ack, entities) = next_snapshot(&mut rw).await;
            assert_eq!(ack, 0);
            assert_eq!(entity(&entities, white.entity_id).pos, [0.0, 0.0, -20.0]);
            assert_eq!(entity(&entities, black.entity_id).pos, [0.0, 0.0, 20.0]);
        }
    }

    /// Skips snapshots; the next other event must be `MatchEnded`, within 1 s.
    async fn expect_ended(rx: &mut mpsc::Receiver<SessionEvent>) -> MatchEndReason {
        timeout(Duration::from_secs(1), async {
            loop {
                match next_event(rx).await {
                    SessionEvent::ToClient(ServerMessage::Snapshot { .. }) => continue,
                    SessionEvent::ToClient(ServerMessage::MatchEnded { reason }) => return reason,
                    _ => panic!("expected MatchEnded"),
                }
            }
        })
        .await
        .expect("timed out waiting for MatchEnded")
    }

    /// The match task has stopped (its command channel is closed).
    async fn expect_stopped(handle: &MatchHandle) {
        timeout(Duration::from_secs(1), async {
            while !handle.is_closed() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("match task should have stopped");
    }

    #[tokio::test]
    async fn when_a_player_leaves_the_opponent_is_told_and_the_match_stops() {
        let (handle, mut rw, mut rb) = start();
        expect_started(&mut rw).await;
        expect_started(&mut rb).await;

        handle
            .send(MatchCommand::Leave {
                session_id: "w".into(),
            })
            .await
            .unwrap();
        assert_eq!(expect_ended(&mut rb).await, MatchEndReason::OpponentLeft);
        expect_stopped(&handle).await;
    }

    #[tokio::test]
    async fn a_leave_from_a_session_not_in_the_match_is_ignored() {
        let (handle, mut rw, mut rb) = start();
        expect_started(&mut rw).await;
        expect_started(&mut rb).await;

        handle
            .send(MatchCommand::Leave {
                session_id: "stranger".into(),
            })
            .await
            .unwrap();
        for _ in 0..3 {
            next_snapshot(&mut rw).await;
        }
        assert!(!handle.is_closed());
    }

    #[tokio::test]
    async fn a_player_whose_session_is_gone_before_the_start_has_left() {
        let (white, rw) = seat("w", "alice");
        let (black, mut rb) = seat("b", "bob");
        drop(rw);
        let handle = Match::new("m1".into(), white, black).spawn();

        expect_started(&mut rb).await;
        assert_eq!(expect_ended(&mut rb).await, MatchEndReason::OpponentLeft);
        expect_stopped(&handle).await;
    }

    #[tokio::test]
    async fn a_player_whose_session_vanishes_mid_match_has_left() {
        let (handle, mut rw, mut rb) = start();
        expect_started(&mut rw).await;
        expect_started(&mut rb).await;
        next_snapshot(&mut rb).await;

        drop(rw);
        assert_eq!(expect_ended(&mut rb).await, MatchEndReason::OpponentLeft);
        expect_stopped(&handle).await;
    }

    #[tokio::test]
    async fn a_match_whose_players_are_both_gone_stops_quietly() {
        let (white, rw) = seat("w", "alice");
        let (black, rb) = seat("b", "bob");
        drop((rw, rb));
        let handle = Match::new("m1".into(), white, black).spawn();
        expect_stopped(&handle).await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_player_with_a_full_queue_has_not_left() {
        let (handle, mut rw, mut rb) = start();
        expect_started(&mut rw).await;
        expect_started(&mut rb).await;

        // Black never reads: wait until its queue is full, then a few more ticks.
        while rb.len() < 64 {
            next_snapshot(&mut rw).await;
        }
        for _ in 0..5 {
            next_snapshot(&mut rw).await;
        }
        assert!(!handle.is_closed());
    }

    #[tokio::test(start_paused = true)]
    async fn match_ended_reaches_a_slow_player_once_it_catches_up() {
        let (handle, mut rw, mut rb) = start();
        expect_started(&mut rw).await;
        expect_started(&mut rb).await;
        while rb.len() < 64 {
            next_snapshot(&mut rw).await;
        }

        handle
            .send(MatchCommand::Leave {
                session_id: "w".into(),
            })
            .await
            .unwrap();
        // White's channel closes once the match has processed the Leave;
        // only then let black catch up, so MatchEnded met a full queue.
        while rw.recv().await.is_some() {}
        assert_eq!(expect_ended(&mut rb).await, MatchEndReason::OpponentLeft);
    }
}
