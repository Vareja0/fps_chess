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

/// Whether a socket's stream error is an incoming message over
/// `max_message` (plan socket-limits D1): tungstenite's capacity error.
pub fn is_oversize(err: &axum::Error) -> bool {
    use std::error::Error as _;
    err.source()
        .and_then(|e| e.downcast_ref::<tungstenite::Error>())
        .is_some_and(|e| matches!(e, tungstenite::Error::Capacity(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // K1
    #[test]
    fn only_a_capacity_error_is_an_oversized_message() {
        use tungstenite::error::{CapacityError, Error};
        let big = axum::Error::new(Error::Capacity(CapacityError::MessageTooLong {
            size: 5000,
            max_size: 4096,
        }));
        assert!(is_oversize(&big));
        assert!(!is_oversize(&axum::Error::new(Error::ConnectionClosed)));
        assert!(!is_oversize(&axum::Error::new(std::io::Error::other(
            "reset"
        ))));
    }
}
