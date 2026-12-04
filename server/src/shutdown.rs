//! The **Server restart** (plan server-restart D3): when it began, until when
//! running matches may play (the **Restart grace**), and what still holds the
//! process up.

use std::{sync::Arc, time::Duration};

use tokio::{sync::watch, time::Instant};

/// Shared by everything that must know of a restart; `Default` = never
/// begun. Cloning shares it.
#[derive(Clone)]
pub struct Shutdown {
    deadline: Arc<watch::Sender<Option<Instant>>>,
}

impl Default for Shutdown {
    fn default() -> Self {
        Self {
            deadline: Arc::new(watch::Sender::new(None)),
        }
    }
}

impl Shutdown {
    /// Begin the restart: running matches may play for `grace` (D3). Only
    /// the first call counts.
    pub fn begin(&self, grace: Duration) {
        self.deadline.send_if_modified(|d| {
            if d.is_some() {
                return false;
            }
            *d = Some(Instant::now() + grace);
            true
        });
    }

    /// The **Restart grace**'s end; `None` before a restart.
    pub fn deadline(&self) -> Option<Instant> {
        *self.deadline.borrow()
    }

    /// Wakes when the restart begins (plan server-restart D6).
    pub fn subscribe(&self) -> watch::Receiver<Option<Instant>> {
        self.deadline.subscribe()
    }

    /// Resolves once the restart has begun and nothing holds it up.
    pub async fn drained(&self) {
        let mut rx = self.deadline.subscribe();
        // The sender lives in `self`, so this cannot fail.
        let _ = rx.wait_for(Option::is_some).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::time::Instant;

    // S1
    #[tokio::test(start_paused = true)]
    async fn the_deadline_is_set_once() {
        let s = Shutdown::default();
        assert_eq!(s.deadline(), None);
        let start = Instant::now();
        s.begin(Duration::from_secs(300));
        assert_eq!(s.deadline(), Some(start + Duration::from_secs(300)));
        s.begin(Duration::from_secs(1));
        assert_eq!(s.deadline(), Some(start + Duration::from_secs(300)));
    }

    // S2 (no holds)
    #[tokio::test(start_paused = true)]
    async fn drained_waits_for_the_restart() {
        let s = Shutdown::default();
        let drained = tokio::time::timeout(Duration::from_secs(1), s.drained()).await;
        assert!(drained.is_err(), "not before begin");
        let other = s.clone();
        tokio::spawn(async move { other.begin(Duration::from_secs(300)) });
        tokio::time::timeout(Duration::from_secs(1), s.drained())
            .await
            .expect("drained once begun with nothing holding");
    }
}
