//! Game loop: one tokio task per match, fixed tick, ECS world (hecs).
//! Server is authoritative; clients only send inputs.

use std::collections::{HashMap, VecDeque};

use shared::{
    chess::Board,
    protocol::{InputFrame, ServerMessage},
    TICK_DT, TICK_RATE_HZ,
};
use tokio::{
    sync::mpsc,
    time::{interval, Duration, MissedTickBehavior},
};

pub mod components;
mod systems;

use components::{ChessPiece, NetId, Player, Transform};

/// Messages from sessions into a match task.
pub enum MatchCommand {
    Join {
        session_id: String,
        name: String,
        tx: mpsc::Sender<ServerMessage>,
    },
    Input {
        session_id: String,
        frame: InputFrame,
    },
    Leave {
        session_id: String,
    },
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
}

/// Max queued inputs per player; older ones are dropped.
const MAX_PENDING_INPUTS: usize = 32;

/// Per-connected-player bookkeeping that is not simulation state.
struct Client {
    entity: hecs::Entity,
    tx: mpsc::Sender<ServerMessage>,
    pending: VecDeque<InputFrame>,
    ack_input_seq: u32,
}

pub struct Match {
    world: hecs::World,
    clients: HashMap<String, Client>,
    tick: u64,
    next_net_id: u64,
}

impl Match {
    pub fn new() -> Self {
        let mut m = Self {
            world: hecs::World::new(),
            clients: HashMap::new(),
            tick: 0,
            next_net_id: 1,
        };
        m.spawn_board(&Board::standard());
        m
    }

    /// Start the match loop on its own task.
    pub fn spawn(self) -> MatchHandle {
        let (tx, rx) = mpsc::channel(1024);
        tokio::spawn(self.run(rx));
        MatchHandle { tx }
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

    async fn run(mut self, mut rx: mpsc::Receiver<MatchCommand>) {
        let mut ticker = interval(Duration::from_secs_f32(1.0 / TICK_RATE_HZ as f32));
        ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(cmd) => self.handle(cmd),
                    None => break,
                },
                _ = ticker.tick() => self.step(),
            }
        }
    }

    fn handle(&mut self, cmd: MatchCommand) {
        match cmd {
            MatchCommand::Join {
                session_id,
                name,
                tx,
            } => {
                let id = self.alloc_net_id();
                let entity = self.world.spawn((
                    NetId(id),
                    Transform {
                        pos: [0.0, 0.0, 0.0],
                        yaw: 0.0,
                    },
                    Player {
                        name,
                        session_id: session_id.clone(),
                    },
                ));
                let _ = tx.try_send(ServerMessage::Welcome {
                    session_id: session_id.clone(),
                    entity_id: id,
                    tick_rate: TICK_RATE_HZ,
                });
                self.clients.insert(
                    session_id,
                    Client {
                        entity,
                        tx,
                        pending: VecDeque::new(),
                        ack_input_seq: 0,
                    },
                );
            }
            MatchCommand::Input { session_id, frame } => {
                if let Some(c) = self.clients.get_mut(&session_id) {
                    if frame.seq > c.ack_input_seq && c.pending.len() < MAX_PENDING_INPUTS {
                        c.pending.push_back(frame);
                    }
                }
            }
            MatchCommand::Leave { session_id } => {
                if let Some(c) = self.clients.remove(&session_id) {
                    let _ = self.world.despawn(c.entity);
                }
            }
        }
    }

    /// One fixed simulation tick, then a snapshot to every client.
    fn step(&mut self) {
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
        for client in self.clients.values() {
            // Drop rather than block when a client falls behind.
            let _ = client.tx.try_send(ServerMessage::Snapshot {
                tick: self.tick,
                ack_input_seq: client.ack_input_seq,
                entities: entities.clone(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(seq: u32) -> InputFrame {
        InputFrame {
            seq,
            move_x: 0.0,
            move_z: 1.0,
            yaw: 0.0,
            pitch: 0.0,
            fire: false,
        }
    }

    #[test]
    fn board_spawns_32_pieces() {
        let m = Match::new();
        assert_eq!(m.world.query::<&ChessPiece>().iter().count(), 32);
    }

    #[test]
    fn inputs_move_player_and_advance_ack() {
        let mut m = Match::new();
        let (tx, mut rx) = mpsc::channel(8);
        m.handle(MatchCommand::Join {
            session_id: "s".into(),
            name: "a".into(),
            tx,
        });
        m.handle(MatchCommand::Input {
            session_id: "s".into(),
            frame: frame(1),
        });
        m.handle(MatchCommand::Input {
            session_id: "s".into(),
            frame: frame(2),
        });
        m.step();

        assert!(matches!(rx.try_recv(), Ok(ServerMessage::Welcome { .. })));
        let Ok(ServerMessage::Snapshot { ack_input_seq, .. }) = rx.try_recv() else {
            panic!("no snapshot")
        };
        assert_eq!(ack_input_seq, 2);

        let entity = m.clients["s"].entity;
        let z = m.world.get::<&Transform>(entity).unwrap().pos[2];
        assert!(z < 0.0, "forward at yaw 0 moves -z, got {z}");
    }

    #[test]
    fn stale_inputs_are_ignored() {
        let mut m = Match::new();
        let (tx, _rx) = mpsc::channel(8);
        m.handle(MatchCommand::Join {
            session_id: "s".into(),
            name: "a".into(),
            tx,
        });
        m.handle(MatchCommand::Input {
            session_id: "s".into(),
            frame: frame(5),
        });
        m.step();
        m.handle(MatchCommand::Input {
            session_id: "s".into(),
            frame: frame(3),
        });
        assert!(m.clients["s"].pending.is_empty());
    }

    #[test]
    fn leave_despawns_player() {
        let mut m = Match::new();
        let (tx, _rx) = mpsc::channel(8);
        m.handle(MatchCommand::Join {
            session_id: "s".into(),
            name: "a".into(),
            tx,
        });
        m.handle(MatchCommand::Leave {
            session_id: "s".into(),
        });
        assert_eq!(m.world.query::<&Player>().iter().count(), 0);
    }
}
