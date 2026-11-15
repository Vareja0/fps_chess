//! Matchmaking. Skeleton: one shared lobby match that everyone joins.
//! Later: queue players, create a match per pairing, publish via Redis so
//! several server processes can share the queue.

use std::sync::OnceLock;

use crate::game::{Match, MatchHandle};

pub struct Matchmaker {
    lobby: OnceLock<MatchHandle>,
}

impl Matchmaker {
    pub fn new() -> Self {
        Self {
            lobby: OnceLock::new(),
        }
    }

    /// Match the caller should join. Lazily starts the lobby on first use
    /// (must be called inside the tokio runtime).
    pub fn assign(&self) -> MatchHandle {
        self.lobby.get_or_init(|| Match::new().spawn()).clone()
    }
}
