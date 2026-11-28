//! Matchmaking: one first-come-first-served queue per **Time control** that
//! pairs players two at a time into their own match (plan time-controls D7).
//! In memory, one server process.

use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
};

use shared::time_control::TimeControl;
use tokio::sync::mpsc;

use crate::{
    game::{Match, MatchHandle, Seat, SessionEvent, WeakMatchHandle},
    services::auth::Identity,
    storage::Storage,
};

type Coin = Box<dyn Fn() -> bool + Send + Sync>;

pub struct Matchmaker {
    /// One queue per time control; strict, never mixed (D7).
    queues: Mutex<HashMap<TimeControl, VecDeque<Seat>>>,
    /// Rejoin token -> its match (ADR-0006). Weak, so it never keeps a match
    /// alive; routing data, not match state.
    rejoin: Mutex<HashMap<String, WeakMatchHandle>>,
    /// `true` = the longer-waiting player of a pair plays white.
    coin: Coin,
    /// Handed to each match so it can record progress (plan accounts D13).
    storage: Storage,
}

impl Matchmaker {
    /// Matchmaker with a fair random coin for side assignment.
    pub fn new(storage: Storage) -> Self {
        Self::with_coin(rand::random::<bool>, storage)
    }

    /// Matchmaker with a chosen coin (tests).
    pub fn with_coin(coin: impl Fn() -> bool + Send + Sync + 'static, storage: Storage) -> Self {
        Self {
            queues: Mutex::new(HashMap::new()),
            rejoin: Mutex::new(HashMap::new()),
            coin: Box::new(coin),
            storage,
        }
    }

    /// Queue a session for `tc`. When two are waiting for it, start a match
    /// for them under `tc`; the match tells both sessions through `tx`. Must
    /// run inside tokio.
    pub fn join(
        &self,
        session_id: String,
        who: Identity,
        tc: TimeControl,
        tx: mpsc::Sender<SessionEvent>,
    ) {
        let pair = {
            let mut queues = self.queues.lock().expect("matchmaker queue poisoned");
            let queue = queues.entry(tc).or_default();
            queue.push_back(Seat {
                session_id,
                name: who.display_name,
                tx,
                rejoin_token: uuid::Uuid::new_v4().to_string(),
                account: who.account,
            });
            // Sessions whose socket died before they could `leave`.
            queue.retain(|seat| !seat.tx.is_closed());
            // The front seat pairs with the first seat of a different
            // account; guests always qualify (plan accounts D3).
            let front = queue
                .front()
                .and_then(|seat| seat.account.as_ref().map(|a| a.id));
            let partner = queue
                .iter()
                .skip(1)
                .position(|seat| front.is_none() || seat.account.as_ref().map(|a| a.id) != front);
            match partner {
                Some(i) => {
                    let second = queue.remove(i + 1);
                    queue.pop_front().zip(second)
                }
                None => None,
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
            let tokens = [white.rejoin_token.clone(), black.rejoin_token.clone()];
            let handle = Match::new(match_id, white, black)
                .timed(tc)
                .recording_to(self.storage.db.clone())
                .spawn()
                .downgrade();
            let mut rejoin = self.rejoin.lock().expect("rejoin registry poisoned");
            rejoin.retain(|_, h| h.upgrade().is_some());
            for token in tokens {
                rejoin.insert(token, handle.clone());
            }
        }
    }

    /// Route `token` to `handle` (plan rematch D13): every `MatchStarted`
    /// does this, so a rematch's fresh tokens rejoin like a queued match's.
    /// Idempotent; weak, like the rest of the registry.
    pub fn register_rejoin(&self, token: String, handle: &MatchHandle) {
        let mut rejoin = self.rejoin.lock().expect("rejoin registry poisoned");
        rejoin.retain(|_, h| h.upgrade().is_some());
        rejoin.insert(token, handle.downgrade());
    }

    /// The running match a rejoin token belongs to.
    pub fn rejoin_handle(&self, token: &str) -> Option<MatchHandle> {
        let mut rejoin = self.rejoin.lock().expect("rejoin registry poisoned");
        let handle = rejoin.get(token).and_then(WeakMatchHandle::upgrade);
        if handle.is_none() {
            rejoin.remove(token);
        }
        handle
    }

    /// Take a session out of the queue. `true` if it was queued; `false` if
    /// it was not (or was already paired off — pairing happens inside `join`).
    pub fn leave(&self, session_id: &str) -> bool {
        let mut queues = self.queues.lock().expect("matchmaker queue poisoned");
        queues.values_mut().any(|queue| {
            let before = queue.len();
            queue.retain(|seat| seat.session_id != session_id);
            queue.len() < before
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        game::{MatchCommand, MatchHandle, SessionEvent},
        services::auth,
    };
    use shared::{chess::Color, protocol::ServerMessage};
    use tokio::{
        sync::mpsc,
        time::{sleep, timeout, Duration},
    };

    fn join(mm: &Matchmaker, session_id: &str, name: &str) -> mpsc::Receiver<SessionEvent> {
        join_on(mm, session_id, name, TimeControl::DEFAULT)
    }

    /// Queue a guest for time control `tc`.
    fn join_on(
        mm: &Matchmaker,
        session_id: &str,
        name: &str,
        tc: TimeControl,
    ) -> mpsc::Receiver<SessionEvent> {
        let (tx, rx) = mpsc::channel(64);
        mm.join(session_id.into(), auth::guest(name), tc, tx);
        rx
    }

    fn tc(id: &str) -> TimeControl {
        id.parse().unwrap()
    }

    /// The time control of the match `rx` was paired into.
    async fn paired_control(rx: &mut mpsc::Receiver<SessionEvent>) -> TimeControl {
        assert!(matches!(next_event(rx).await, SessionEvent::Assigned(..)));
        match next_event(rx).await {
            SessionEvent::ToClient(ServerMessage::MatchStarted { time_control, .. }) => {
                time_control
            }
            _ => panic!("second event must be MatchStarted"),
        }
    }

    #[tokio::test]
    async fn only_players_of_the_same_time_control_are_paired() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let mut a = join_on(&mm, "a", "alice", tc("3+2"));
        let mut b = join_on(&mm, "b", "bob", tc("5+0"));
        assert_still_waiting(&mut a).await;
        assert_still_waiting(&mut b).await;

        let mut c = join_on(&mm, "c", "carol", tc("3+2"));
        assert_eq!(paired_control(&mut a).await, tc("3+2"));
        assert_eq!(paired_control(&mut c).await, tc("3+2"));
        assert_still_waiting(&mut b).await;
    }

    #[tokio::test]
    async fn leaving_works_from_any_time_controls_queue() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let _a = join_on(&mm, "a", "alice", tc("1+0"));
        assert!(mm.leave("a"));
        let mut b = join_on(&mm, "b", "bob", tc("1+0"));
        assert_still_waiting(&mut b).await;
    }

    /// Queue a session logged in as account `id`.
    fn join_as(
        mm: &Matchmaker,
        session_id: &str,
        id: u128,
        name: &str,
    ) -> mpsc::Receiver<SessionEvent> {
        let (tx, rx) = mpsc::channel(64);
        mm.join(
            session_id.into(),
            auth::account(uuid::Uuid::from_u128(id), name.into()),
            TimeControl::DEFAULT,
            tx,
        );
        rx
    }

    #[tokio::test]
    async fn one_account_queued_twice_never_meets_itself() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let mut a1 = join_as(&mm, "a1", 1, "neo");
        let mut a2 = join_as(&mm, "a2", 1, "neo");
        assert_still_waiting(&mut a1).await;
        assert_still_waiting(&mut a2).await;

        // A different account pairs with the front seat; the duplicate waits.
        let mut b = join_as(&mm, "b", 2, "trinity");
        assert_eq!(paired(&mut a1).await.2, "trinity");
        assert_eq!(paired(&mut b).await.2, "neo");
        assert_still_waiting(&mut a2).await;

        // A guest always qualifies.
        let mut g = join(&mm, "g", "guest1");
        assert_eq!(paired(&mut a2).await.2, "guest1");
        assert_eq!(paired(&mut g).await.2, "neo");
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
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let mut a = join(&mm, "a", "alice");
        assert_still_waiting(&mut a).await;
    }

    #[tokio::test]
    async fn two_queued_players_are_paired_into_one_match_on_opposite_sides() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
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
        let mm = Matchmaker::with_coin(|| false, Storage::none());
        let mut a = join(&mm, "a", "alice");
        let mut b = join(&mm, "b", "bob");

        assert_eq!(paired(&mut a).await.1, Color::Black);
        assert_eq!(paired(&mut b).await.1, Color::White);
    }

    #[tokio::test]
    async fn a_third_player_waits_for_a_fourth_and_gets_a_separate_match() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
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
        let mm = Matchmaker::with_coin(|| true, Storage::none());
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
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        drop(join(&mm, "a", "alice"));
        let mut b = join(&mm, "b", "bob");
        assert_still_waiting(&mut b).await;

        let mut c = join(&mm, "c", "carol");
        assert_eq!(paired(&mut b).await.2, "carol");
        assert_eq!(paired(&mut c).await.2, "bob");
    }

    #[tokio::test]
    async fn leaving_when_not_queued_changes_nothing() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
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

    /// Reads `Assigned` and `MatchStarted`; returns the handle and token.
    async fn paired_with_token(rx: &mut mpsc::Receiver<SessionEvent>) -> (MatchHandle, String) {
        let SessionEvent::Assigned(handle, _) = next_event(rx).await else {
            panic!("first event must be Assigned");
        };
        match next_event(rx).await {
            SessionEvent::ToClient(ServerMessage::MatchStarted { rejoin_token, .. }) => {
                (handle, rejoin_token)
            }
            _ => panic!("second event must be MatchStarted"),
        }
    }

    #[tokio::test]
    async fn each_player_gets_its_own_rejoin_token() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let mut a = join(&mm, "a", "alice");
        let mut b = join(&mm, "b", "bob");
        let (_, token_a) = paired_with_token(&mut a).await;
        let (_, token_b) = paired_with_token(&mut b).await;
        assert!(!token_a.is_empty());
        assert!(!token_b.is_empty());
        assert_ne!(token_a, token_b);
    }

    #[tokio::test]
    async fn a_rejoin_token_finds_its_running_match_only() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let mut a = join(&mm, "a", "alice");
        let mut b = join(&mm, "b", "bob");
        let (handle, token) = paired_with_token(&mut a).await;
        paired_with_token(&mut b).await;
        assert!(mm.rejoin_handle(&token).is_some());
        assert!(mm.rejoin_handle("nope").is_none());

        handle
            .send(MatchCommand::Resign {
                session_id: "a".into(),
            })
            .await
            .unwrap();
        // The finished pairing stays reachable for its rematch window, to
        // answer an old token with `RejoinRejected` (plan rematch D4).
        assert!(mm.rejoin_handle(&token).is_some());
        // Both sessions gone: rematch closes and the task stops.
        drop((a, b));
        timeout(Duration::from_secs(1), async {
            while !handle.is_closed() {
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("match should stop");
        assert!(mm.rejoin_handle(&token).is_none());
    }

    #[tokio::test]
    async fn leave_reports_whether_it_removed_the_seat() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        assert!(!mm.leave("nobody"));
        let _a = join(&mm, "a", "alice");
        assert!(mm.leave("a"));
        assert!(!mm.leave("a"));

        // Paired off = no longer in the queue: leave reports false.
        let mut b = join(&mm, "b", "bob");
        let mut c = join(&mm, "c", "carol");
        paired(&mut b).await;
        paired(&mut c).await;
        assert!(!mm.leave("b"));
    }

    #[tokio::test]
    async fn the_token_registry_does_not_keep_a_match_alive() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let mut a = join(&mm, "a", "alice");
        let mut b = join(&mm, "b", "bob");
        // Read and drop every handle the sessions were given.
        drop(paired_with_token(&mut a).await);
        drop(paired_with_token(&mut b).await);
        // With no handle left the match stops and drops its seat senders.
        timeout(Duration::from_secs(1), async {
            while a.recv().await.is_some() {}
        })
        .await
        .expect("match should stop once no handle is left");
    }
}
