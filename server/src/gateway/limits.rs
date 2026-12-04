//! **Socket limits** (plan socket-limits): what one WebSocket may send.

/// The numbers, production defaults in `Default`; tests use small ones.
#[derive(Debug, Clone)]
pub struct SocketLimits {
    /// Largest incoming message and frame, in bytes (D1).
    pub max_message: usize,
}

impl Default for SocketLimits {
    fn default() -> Self {
        Self { max_message: 4096 }
    }
}
