//! Matchmaking: a first-come-first-served queue that pairs players two at a
//! time into their own match. In memory, one server process.

use std::{collections::VecDeque, sync::Mutex};

use tokio::sync::mpsc;

use crate::game::{Match, Seat, SessionEvent};

type Coin = Box<dyn Fn() -> bool + Send + Sync>;

pub struct Matchmaker {
    queue: Mutex<VecDeque<Seat>>,
    /// `true` = the longer-waiting player of a pair plays white.
    coin: Coin,
}

impl Matchmaker {
    /// Matchmaker with a fair random coin for side assignment.
    pub fn new() -> Self {
        Self::with_coin(rand::random::<bool>)
    }

    /// Matchmaker with a chosen coin (tests).
    pub fn with_coin(coin: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        Self {
            queue: Mutex::new(VecDeque::new()),
            coin: Box::new(coin),
        }
    }

    /// Queue a session. When two are waiting, start a match for them; the
    /// match tells both sessions through `tx`. Must run inside tokio.
    pub fn join(&self, session_id: String, name: String, tx: mpsc::Sender<SessionEvent>) {
        let pair = {
            let mut queue = self.queue.lock().expect("matchmaker queue poisoned");
            queue.push_back(Seat {
                session_id,
                name,
                tx,
            });
            // Sessions whose socket died before they could `leave`.
            queue.retain(|seat| !seat.tx.is_closed());
            if queue.len() >= 2 {
                queue.pop_front().zip(queue.pop_front())
            } else {
                None
            }
        };
        if let Some((first, second)) = pair {
            let (white, black) = if (self.coin)() {
                (first, second)
            } else {
                (second, first)
            };
            let match_id = uuid::Uuid::new_v4().to_string();
            tracing::info!(%match_id, white = %white.name, black = %black.name, "match started");
            Match::new(match_id, white, black).spawn();
        }
    }

    /// Take a session out of the queue. No-op if it is not queued.
    pub fn leave(&self, session_id: &str) {
        let mut queue = self.queue.lock().expect("matchmaker queue poisoned");
        queue.retain(|seat| seat.session_id != session_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::SessionEvent;
    use shared::{chess::Color, protocol::ServerMessage};
    use tokio::{
        sync::mpsc,
        time::{sleep, timeout, Duration},
    };

    fn join(mm: &Matchmaker, session_id: &str, name: &str) -> mpsc::Receiver<SessionEvent> {
        let (tx, rx) = mpsc::channel(64);
        mm.join(session_id.into(), name.into(), tx);
        rx
    }

    async fn next_event(rx: &mut mpsc::Receiver<SessionEvent>) -> SessionEvent {
        timeout(Duration::from_secs(1), rx.recv())
            .await
            .expect("timed out waiting for an event")
            .expect("event channel closed")
    }

    /// `(match_id, side, opponent_name)` after `Assigned` then `MatchStarted`.
    async fn paired(rx: &mut mpsc::Receiver<SessionEvent>) -> (String, Color, String) {
        assert!(
            matches!(next_event(rx).await, SessionEvent::Assigned(..)),
            "first event must be Assigned"
        );
        match next_event(rx).await {
            SessionEvent::ToClient(ServerMessage::MatchStarted {
                match_id,
                side,
                opponent_name,
                ..
            }) => (match_id, side, opponent_name),
            _ => panic!("second event must be MatchStarted"),
        }
    }

    async fn assert_still_waiting(rx: &mut mpsc::Receiver<SessionEvent>) {
        sleep(Duration::from_millis(50)).await;
        assert!(
            matches!(rx.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
            "a session waiting in the queue must receive nothing"
        );
    }

    #[tokio::test]
    async fn a_lone_player_waits_in_the_queue() {
        let mm = Matchmaker::with_coin(|| true);
        let mut a = join(&mm, "a", "alice");
        assert_still_waiting(&mut a).await;
    }

    #[tokio::test]
    async fn two_queued_players_are_paired_into_one_match_on_opposite_sides() {
        let mm = Matchmaker::with_coin(|| true);
        let mut a = join(&mm, "a", "alice");
        let mut b = join(&mm, "b", "bob");

        let (match_a, side_a, opp_a) = paired(&mut a).await;
        let (match_b, side_b, opp_b) = paired(&mut b).await;
        assert_eq!(match_a, match_b);
        assert_eq!((side_a, side_b), (Color::White, Color::Black));
        assert_eq!(opp_a, "bob");
        assert_eq!(opp_b, "alice");
    }

    #[tokio::test]
    async fn the_coin_decides_which_player_is_white() {
        let mm = Matchmaker::with_coin(|| false);
        let mut a = join(&mm, "a", "alice");
        let mut b = join(&mm, "b", "bob");

        assert_eq!(paired(&mut a).await.1, Color::Black);
        assert_eq!(paired(&mut b).await.1, Color::White);
    }

    #[tokio::test]
    async fn a_third_player_waits_for_a_fourth_and_gets_a_separate_match() {
        let mm = Matchmaker::with_coin(|| true);
        let mut a = join(&mm, "a", "alice");
        let _b = join(&mm, "b", "bob");
        let mut c = join(&mm, "c", "carol");

        let (first, _, _) = paired(&mut a).await;
        assert_still_waiting(&mut c).await;

        let mut d = join(&mm, "d", "dave");
        let (match_c, _, opp_c) = paired(&mut c).await;
        let (match_d, _, opp_d) = paired(&mut d).await;
        assert_eq!(match_c, match_d);
        assert_ne!(match_c, first);
        assert_eq!(opp_c, "dave");
        assert_eq!(opp_d, "carol");
    }

    #[tokio::test]
    async fn a_player_who_leaves_the_queue_is_never_paired() {
        let mm = Matchmaker::with_coin(|| true);
        let _a = join(&mm, "a", "alice");
        mm.leave("a");
        let mut b = join(&mm, "b", "bob");
        assert_still_waiting(&mut b).await;

        let mut c = join(&mm, "c", "carol");
        assert_eq!(paired(&mut b).await.2, "carol");
        assert_eq!(paired(&mut c).await.2, "bob");
    }

    #[tokio::test]
    async fn a_queued_session_that_died_is_skipped() {
        let mm = Matchmaker::with_coin(|| true);
        drop(join(&mm, "a", "alice"));
        let mut b = join(&mm, "b", "bob");
        assert_still_waiting(&mut b).await;

        let mut c = join(&mm, "c", "carol");
        assert_eq!(paired(&mut b).await.2, "carol");
        assert_eq!(paired(&mut c).await.2, "bob");
    }

    #[tokio::test]
    async fn leaving_when_not_queued_changes_nothing() {
        let mm = Matchmaker::with_coin(|| true);
        let mut a = join(&mm, "a", "alice");
        let mut b = join(&mm, "b", "bob");
        paired(&mut a).await;
        paired(&mut b).await;

        mm.leave("a");
        mm.leave("nobody");
        let mut c = join(&mm, "c", "carol");
        let mut d = join(&mm, "d", "dave");
        assert_eq!(paired(&mut c).await.2, "dave");
        assert_eq!(paired(&mut d).await.2, "carol");
    }
}
