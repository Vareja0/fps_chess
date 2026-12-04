//! Matchmaking: one first-come-first-served queue per **Time control** that
//! pairs players two at a time into their own match (plan time-controls D7).
//! In memory, one server process. Also holds the open **Invite**s of
//! **Private match**es (plan private-match D10).

use crate::shutdown::Shutdown;
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use shared::{
    protocol::{Difficulty, ServerMessage},
    time_control::TimeControl,
};
use tokio::{sync::mpsc, task::JoinHandle};

use crate::{
    game::{bot, Match, MatchHandle, Seat, SessionEvent, WeakMatchHandle},
    metrics::Metrics,
    services::auth::Identity,
    storage::Storage,
};

type Coin = Box<dyn Fn() -> bool + Send + Sync>;

/// How long an **Invite** stays open unused (plan private-match D4).
pub const INVITE_TTL: Duration = Duration::from_secs(10 * 60);

/// The **Invite code** alphabet: no 0, O, 1, I or L (D3).
const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const CODE_LEN: usize = 8;

/// Why `join_invite` refused (D6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InviteRefused {
    /// Unknown, expired, used or cancelled code, or a host who is gone.
    Unavailable,
    /// The host's own account.
    OwnInvite,
}

/// An open invite: the host's seat, waiting.
struct Invite {
    /// Tells this invite from a later one under the same code (M10).
    id: u64,
    seat: Seat,
    tc: TimeControl,
    /// The expiry task; aborted when the invite goes any other way.
    expiry: JoinHandle<()>,
}

type Invites = Arc<Mutex<HashMap<String, Invite>>>;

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
    /// Open invites by code. Never held together with `queues`.
    invites: Invites,
    next_invite: AtomicU64,
    invite_ttl: Duration,
    /// Handed to every match it starts (plan observability D3).
    metrics: Metrics,
    /// The duels' **Time limit** (plan e2e-smoke D3).
    duel_limit: std::time::Duration,
    /// The **Server restart** (plan server-restart D5).
    shutdown: Shutdown,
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
            invites: Arc::new(Mutex::new(HashMap::new())),
            next_invite: AtomicU64::new(0),
            invite_ttl: INVITE_TTL,
            metrics: Metrics::default(),
            duel_limit: crate::game::DUEL_TIME_LIMIT,
            shutdown: Shutdown::default(),
        }
    }

    /// Refuse to pair or open anything once this restart begins (plan
    /// server-restart D5).
    pub fn shutdown(mut self, shutdown: Shutdown) -> Self {
        self.shutdown = shutdown;
        self
    }

    /// A **Server restart** is under way: nothing new starts (D5).
    fn restarting(&self) -> bool {
        self.shutdown.deadline().is_some()
    }

    /// Count in `metrics`: every match it starts, and the queue lengths.
    pub fn metered(mut self, metrics: Metrics) -> Self {
        self.metrics = metrics;
        self
    }

    /// Every match it starts runs its duels with this **Time limit** (the
    /// `DUEL_TIME_LIMIT_SECS` setting, plan e2e-smoke D3).
    pub fn duel_limit(mut self, limit: std::time::Duration) -> Self {
        self.duel_limit = limit;
        self
    }

    /// Seats waiting per time control, every preset included; a seat whose
    /// session is gone does not count (plan observability D4). Reads only.
    pub fn queue_lengths(&self) -> Vec<(TimeControl, usize)> {
        let queues = self.queues.lock().expect("matchmaker queue poisoned");
        TimeControl::PRESETS
            .iter()
            .map(|tc| {
                let open = queues
                    .get(tc)
                    .map_or(0, |q| q.iter().filter(|s| !s.tx.is_closed()).count());
                (*tc, open)
            })
            .collect()
    }

    /// The same matchmaker with invites open for `ttl` (tests, plan
    /// private-match G8).
    #[cfg(test)]
    pub fn with_invite_ttl(mut self, ttl: Duration) -> Self {
        self.invite_ttl = ttl;
        self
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
        if self.restarting() {
            return;
        }
        let pair = {
            let mut queues = self.queues.lock().expect("matchmaker queue poisoned");
            let queue = queues.entry(tc).or_default();
            queue.push_back(seat(session_id, who, tx));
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
            self.start_pair(first, second, tc);
        }
    }

    /// Start a match for a pair under `tc`; `true` from the coin makes
    /// `first` white. Queued and private matches alike (D1, D8).
    fn start_pair(&self, first: Seat, second: Seat, tc: TimeControl) {
        let (white, black) = if (self.coin)() {
            (first, second)
        } else {
            (second, first)
        };
        self.spawn_match(white, black, tc, self.storage.db.clone());
    }

    /// Start a match against a **Bot** of `level` for this session under
    /// `tc`, at once and outside the queue, side by the coin (plan bot D11).
    /// Never recorded (D2); only the player's rejoin token is registered
    /// (D9b). Must run inside tokio.
    pub fn start_bot_match(
        &self,
        session_id: String,
        who: Identity,
        tc: TimeControl,
        level: Difficulty,
        tx: mpsc::Sender<SessionEvent>,
    ) {
        if self.restarting() {
            return;
        }
        let player = seat(session_id, who, tx);
        let token = player.rejoin_token.clone();
        let (bot, _task) = bot::spawn(level, rand::random());
        let (white, black) = if (self.coin)() {
            (player, bot)
        } else {
            (bot, player)
        };
        self.register(self.launch(white, black, tc, None), vec![token]);
    }

    /// Spawn a match and register both rejoin tokens.
    fn spawn_match(&self, white: Seat, black: Seat, tc: TimeControl, db: Option<sqlx::PgPool>) {
        let tokens = vec![white.rejoin_token.clone(), black.rejoin_token.clone()];
        self.register(self.launch(white, black, tc, db), tokens);
    }

    fn launch(
        &self,
        white: Seat,
        black: Seat,
        tc: TimeControl,
        db: Option<sqlx::PgPool>,
    ) -> WeakMatchHandle {
        let match_id = uuid::Uuid::new_v4().to_string();
        tracing::info!(%match_id, white = %white.name, black = %black.name, "match started");
        Match::new(match_id, white, black)
            .timed(tc)
            .recording_to(db)
            .metered(self.metrics.clone())
            .duel_limit(self.duel_limit)
            .shutdown(self.shutdown.clone())
            .spawn()
            .downgrade()
    }

    fn register(&self, handle: WeakMatchHandle, tokens: Vec<String>) {
        let mut rejoin = self.rejoin.lock().expect("rejoin registry poisoned");
        rejoin.retain(|_, h| h.upgrade().is_some());
        for token in tokens {
            rejoin.insert(token, handle.clone());
        }
    }

    /// Open an **Invite** for `tc` hosted by this session; its code. It
    /// closes when used, cancelled (`leave`) or after the TTL, when the host
    /// is told `InviteExpired` (D4, D10). Must run inside tokio.
    pub fn create_invite(
        &self,
        session_id: String,
        who: Identity,
        tc: TimeControl,
        tx: mpsc::Sender<SessionEvent>,
    ) -> Option<String> {
        if self.restarting() {
            return None;
        }
        let id = self.next_invite.fetch_add(1, Ordering::Relaxed);
        let mut invites = self.invites.lock().expect("invites poisoned");
        let code = loop {
            let code = new_code();
            if !invites.contains_key(&code) {
                break code;
            }
        };
        // The deadline counts from now, not from the task's first poll.
        let deadline = tokio::time::Instant::now() + self.invite_ttl;
        let expiry = tokio::spawn(expire(self.invites.clone(), code.clone(), id, deadline));
        invites.insert(
            code.clone(),
            Invite {
                id,
                seat: seat(session_id, who, tx),
                tc,
                expiry,
            },
        );
        Some(code)
    }

    /// The **Invite preview** of `code` (case-insensitive, trimmed): the
    /// host's display name and the time control while the invite is open
    /// and its host still there (plan invite-preview D1, D2). Only reads.
    pub fn invite_preview(&self, code: &str) -> Option<(String, TimeControl)> {
        let code = code.trim().to_uppercase();
        let invites = self.invites.lock().expect("invites poisoned");
        let invite = invites.get(&code).filter(|i| !i.seat.tx.is_closed())?;
        Some((invite.seat.name.clone(), invite.tc))
    }

    /// Use invite `code` (case-insensitive, trimmed): pair this session with
    /// its host (D10). Checked in order: unknown, host gone, own account.
    pub fn join_invite(
        &self,
        session_id: String,
        who: Identity,
        code: &str,
        tx: mpsc::Sender<SessionEvent>,
    ) -> Result<(), InviteRefused> {
        if self.restarting() {
            return Err(InviteRefused::Unavailable);
        }
        let code = code.trim().to_uppercase();
        let host = {
            let mut invites = self.invites.lock().expect("invites poisoned");
            let Some(invite) = invites.get(&code) else {
                return Err(InviteRefused::Unavailable);
            };
            if invite.seat.tx.is_closed() {
                let gone = invites.remove(&code).expect("just found");
                gone.expiry.abort();
                return Err(InviteRefused::Unavailable);
            }
            let host_account = invite.seat.account.as_ref().map(|a| a.id);
            if host_account.is_some() && host_account == who.account.as_ref().map(|a| a.id) {
                return Err(InviteRefused::OwnInvite);
            }
            let used = invites.remove(&code).expect("just found");
            used.expiry.abort();
            used
        };
        self.start_pair(host.seat, seat(session_id, who, tx), host.tc);
        Ok(())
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

    /// Take a session out of the queue, or close the invite it hosts.
    /// `true` if it was queued or hosting; `false` if it was not (or was
    /// already paired off — pairing happens inside `join` / `join_invite`).
    pub fn leave(&self, session_id: &str) -> bool {
        let queued = {
            let mut queues = self.queues.lock().expect("matchmaker queue poisoned");
            queues.values_mut().any(|queue| {
                let before = queue.len();
                queue.retain(|seat| seat.session_id != session_id);
                queue.len() < before
            })
        };
        let mut invites = self.invites.lock().expect("invites poisoned");
        let hosted = invites
            .iter()
            .find(|(_, invite)| invite.seat.session_id == session_id)
            .map(|(code, _)| code.clone());
        let cancelled = hosted.and_then(|code| invites.remove(&code));
        if let Some(invite) = &cancelled {
            invite.expiry.abort();
        }
        queued || cancelled.is_some()
    }
}

/// A new seat for `who`, with a fresh rejoin token (ADR-0006).
fn seat(session_id: String, who: Identity, tx: mpsc::Sender<SessionEvent>) -> Seat {
    Seat {
        session_id,
        name: who.display_name,
        tx,
        rejoin_token: uuid::Uuid::new_v4().to_string(),
        account: who.account,
        bot: None,
    }
}

/// A random **Invite code** (D3).
fn new_code() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    (0..CODE_LEN)
        .map(|_| char::from(CODE_ALPHABET[rng.gen_range(0..CODE_ALPHABET.len())]))
        .collect()
}

/// The expiry task of invite `id`: at `deadline`, close it if it is still
/// open and tell its host (D4).
async fn expire(invites: Invites, code: String, id: u64, deadline: tokio::time::Instant) {
    tokio::time::sleep_until(deadline).await;
    let expired = {
        let mut invites = invites.lock().expect("invites poisoned");
        match invites.get(&code) {
            Some(invite) if invite.id == id => invites.remove(&code),
            _ => None,
        }
    };
    if let Some(invite) = expired {
        // An error means the host's session is gone (or hopelessly behind).
        let _ = invite
            .seat
            .tx
            .try_send(SessionEvent::ToClient(ServerMessage::InviteExpired));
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

    // ---- server restart (plan server-restart) -------------------------------

    // K1
    #[tokio::test]
    async fn nothing_new_starts_during_a_restart() {
        let shutdown = crate::shutdown::Shutdown::default();
        let mm = Matchmaker::with_coin(|| true, Storage::none()).shutdown(shutdown.clone());
        shutdown.begin(Duration::from_secs(300));
        let mut a = join_on(&mm, "a", "alice", tc("3+2"));
        let mut b = join_on(&mm, "b", "bob", tc("3+2"));
        assert_no_event(&mut a).await;
        assert_no_event(&mut b).await;
        assert!(mm.queue_lengths().iter().all(|(_, n)| *n == 0));

        let (tx, mut bot) = mpsc::channel(64);
        mm.start_bot_match(
            "c".into(),
            auth::guest("carol"),
            tc("3+2"),
            Difficulty::Easy,
            tx,
        );
        assert_no_event(&mut bot).await;

        let (tx, mut host) = mpsc::channel(64);
        assert_eq!(
            mm.create_invite("d".into(), auth::guest("dave"), tc("3+2"), tx),
            None
        );
        assert_no_event(&mut host).await;

        // An invite opened before the restart cannot be joined during it.
        let shutdown_later = crate::shutdown::Shutdown::default();
        let mm_later =
            Matchmaker::with_coin(|| true, Storage::none()).shutdown(shutdown_later.clone());
        let (tx, mut host) = mpsc::channel(64);
        let code = mm_later
            .create_invite("e".into(), auth::guest("erin"), tc("3+2"), tx)
            .expect("open before the restart");
        shutdown_later.begin(Duration::from_secs(300));
        let (tx, mut guest) = mpsc::channel(64);
        assert!(mm_later
            .join_invite("f".into(), auth::guest("fay"), &code, tx)
            .is_err());
        assert_no_event(&mut host).await;
        assert_no_event(&mut guest).await;
    }

    /// No event came, the seat's channel still open or already dropped.
    async fn assert_no_event(rx: &mut mpsc::Receiver<SessionEvent>) {
        sleep(Duration::from_millis(50)).await;
        assert!(rx.try_recv().is_err(), "nothing must start");
    }

    // ---- private match invites (plan private-match) -------------------------

    /// `who` hosts an invite for `tc`; its code and the host's events.
    fn host(
        mm: &Matchmaker,
        session_id: &str,
        who: auth::Identity,
        tc: TimeControl,
    ) -> (String, mpsc::Receiver<SessionEvent>) {
        let (tx, rx) = mpsc::channel(64);
        (
            mm.create_invite(session_id.into(), who, tc, tx).unwrap(),
            rx,
        )
    }

    /// `who` uses `code`; the answer and the friend's events.
    fn use_invite(
        mm: &Matchmaker,
        session_id: &str,
        who: auth::Identity,
        code: &str,
    ) -> (Result<(), InviteRefused>, mpsc::Receiver<SessionEvent>) {
        let (tx, rx) = mpsc::channel(64);
        (mm.join_invite(session_id.into(), who, code, tx), rx)
    }

    // M1
    #[tokio::test]
    async fn a_friend_with_the_code_is_paired_with_the_host() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (code, mut alice) = host(&mm, "h", auth::guest("alice"), tc("3+2"));
        assert_eq!(code.len(), 8);
        assert!(
            code.bytes()
                .all(|b| b"ABCDEFGHJKMNPQRSTUVWXYZ23456789".contains(&b)),
            "{code}"
        );
        assert_still_waiting(&mut alice).await;
        let (answer, mut bob) = use_invite(&mm, "f", auth::guest("bob"), &code);
        assert_eq!(answer, Ok(()));
        let (id_a, side_a, opp_a) = paired(&mut alice).await;
        let (id_b, side_b, opp_b) = paired(&mut bob).await;
        assert_eq!(id_a, id_b);
        assert_eq!(
            (side_a, side_b),
            (Color::White, Color::Black),
            "coin true: host is white"
        );
        assert_eq!((opp_a.as_str(), opp_b.as_str()), ("bob", "alice"));
    }

    // M1: the invite's time control is the match's.
    #[tokio::test]
    async fn the_private_match_has_the_invites_time_control() {
        let mm = Matchmaker::with_coin(|| false, Storage::none());
        let (code, mut alice) = host(&mm, "h", auth::guest("alice"), tc("3+2"));
        let (_, mut bob) = use_invite(&mm, "f", auth::guest("bob"), &code);
        assert_eq!(paired_control(&mut alice).await, tc("3+2"));
        assert_eq!(paired_control(&mut bob).await, tc("3+2"));
    }

    // M2
    #[tokio::test]
    async fn invite_codes_ignore_case_and_spaces() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (code, mut alice) = host(&mm, "h", auth::guest("alice"), tc("5+0"));
        let typed = format!("  {}  ", code.to_lowercase());
        let (answer, mut bob) = use_invite(&mm, "f", auth::guest("bob"), &typed);
        assert_eq!(answer, Ok(()));
        paired(&mut alice).await;
        paired(&mut bob).await;
    }

    // M3
    #[tokio::test]
    async fn an_invite_is_used_once() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (code, _alice) = host(&mm, "h", auth::guest("alice"), tc("3+2"));
        let (first, _bob) = use_invite(&mm, "f", auth::guest("bob"), &code);
        assert_eq!(first, Ok(()));
        let (second, _carol) = use_invite(&mm, "c", auth::guest("carol"), &code);
        assert_eq!(second, Err(InviteRefused::Unavailable));
    }

    // M4
    #[tokio::test]
    async fn an_unknown_code_is_unavailable() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (answer, _bob) = use_invite(&mm, "f", auth::guest("bob"), "ABCD2345");
        assert_eq!(answer, Err(InviteRefused::Unavailable));
    }

    fn account(id: u128, name: &str) -> auth::Identity {
        auth::account(uuid::Uuid::from_u128(id), name.into())
    }

    // M5a
    #[tokio::test]
    async fn the_host_cannot_join_its_own_invite() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (code, mut neo) = host(&mm, "h", account(1, "neo"), tc("3+2"));
        let (own, _again) = use_invite(&mm, "h2", account(1, "neo"), &code);
        assert_eq!(own, Err(InviteRefused::OwnInvite));
        let (answer, mut trinity) = use_invite(&mm, "f", account(2, "trinity"), &code);
        assert_eq!(answer, Ok(()), "the invite stayed open");
        assert_eq!(paired(&mut neo).await.2, "trinity");
        assert_eq!(paired(&mut trinity).await.2, "neo");
    }

    // M5b
    #[tokio::test]
    async fn a_gone_host_is_unavailable_even_to_its_own_account() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (code, neo) = host(&mm, "h", account(1, "neo"), tc("3+2"));
        drop(neo);
        let (answer, _again) = use_invite(&mm, "h2", account(1, "neo"), &code);
        assert_eq!(answer, Err(InviteRefused::Unavailable));
    }

    // M6
    #[tokio::test]
    async fn a_cancelled_invite_is_unavailable() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (code, _alice) = host(&mm, "h", auth::guest("alice"), tc("3+2"));
        assert!(mm.leave("h"));
        let (answer, _bob) = use_invite(&mm, "f", auth::guest("bob"), &code);
        assert_eq!(answer, Err(InviteRefused::Unavailable));
        assert!(!mm.leave("h"), "nothing left to leave");
    }

    // M7
    #[tokio::test]
    async fn an_invite_whose_host_left_is_unavailable_and_closed() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (code, alice) = host(&mm, "h", auth::guest("alice"), tc("3+2"));
        drop(alice);
        let (answer, _bob) = use_invite(&mm, "f", auth::guest("bob"), &code);
        assert_eq!(answer, Err(InviteRefused::Unavailable));
        assert!(!mm.leave("h"), "the invite was removed");
    }

    // M8
    #[tokio::test]
    async fn a_host_is_not_in_the_queue() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (_code, mut alice) = host(&mm, "h", auth::guest("alice"), tc("3+2"));
        let mut bob = join_on(&mm, "b", "bob", tc("3+2"));
        assert_still_waiting(&mut alice).await;
        assert_still_waiting(&mut bob).await;
    }

    // M11
    #[tokio::test]
    async fn leaving_after_the_invite_was_used_finds_nothing() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (code, _alice) = host(&mm, "h", auth::guest("alice"), tc("3+2"));
        let (_, _bob) = use_invite(&mm, "f", auth::guest("bob"), &code);
        assert!(!mm.leave("h"));
    }

    // M9
    #[tokio::test(start_paused = true)]
    async fn an_invite_expires_after_ten_minutes_and_tells_its_host() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (early, _alice) = host(&mm, "h1", auth::guest("alice"), tc("3+2"));
        let (late, mut carol) = host(&mm, "h2", auth::guest("carol"), tc("3+2"));
        tokio::time::advance(INVITE_TTL - Duration::from_secs(1)).await;
        let (answer, _bob) = use_invite(&mm, "f", auth::guest("bob"), &early);
        assert_eq!(answer, Ok(()), "still open just before the TTL");
        tokio::time::advance(Duration::from_secs(1)).await;
        assert!(matches!(
            next_event(&mut carol).await,
            SessionEvent::ToClient(ServerMessage::InviteExpired)
        ));
        let (answer, _dave) = use_invite(&mm, "d", auth::guest("dave"), &late);
        assert_eq!(answer, Err(InviteRefused::Unavailable));
    }

    // A cancelled invite's expiry never fires (plan private-match edge cases).
    #[tokio::test(start_paused = true)]
    async fn a_cancelled_invite_tells_its_host_nothing_later() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (_code, mut alice) = host(&mm, "h", auth::guest("alice"), tc("3+2"));
        assert!(mm.leave("h"));
        tokio::time::advance(INVITE_TTL + Duration::from_secs(1)).await;
        // The invite (and its sender) is gone: the channel is closed, empty.
        assert!(matches!(
            alice.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
    }

    // M10
    #[tokio::test(start_paused = true)]
    async fn an_old_expiry_never_closes_a_newer_invite() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (_first, _alice) = host(&mm, "h", auth::guest("alice"), tc("3+2"));
        tokio::time::advance(Duration::from_secs(5 * 60)).await;
        assert!(mm.leave("h"));
        let (second, mut alice) = host(&mm, "h", auth::guest("alice"), tc("3+2"));
        // Past the first invite's TTL, not the second's.
        tokio::time::advance(Duration::from_secs(5 * 60 + 1)).await;
        assert_still_waiting(&mut alice).await;
        let (answer, _bob) = use_invite(&mm, "f", auth::guest("bob"), &second);
        assert_eq!(answer, Ok(()));
    }

    // ---- invite preview (plan invite-preview P1-P3) --------------------------

    // P1
    #[tokio::test]
    async fn an_open_invite_previews_its_host_and_time_control() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (code, _neo) = host(&mm, "h", account(1, "neo"), tc("3+2"));
        assert_eq!(
            mm.invite_preview(&code),
            Some(("neo".to_string(), tc("3+2")))
        );
        let typed = format!(" {} ", code.to_lowercase());
        assert_eq!(
            mm.invite_preview(&typed),
            Some(("neo".to_string(), tc("3+2")))
        );
        let (guest_code, _g) = host(&mm, "g", auth::guest("  carol  "), tc("5+0"));
        assert_eq!(
            mm.invite_preview(&guest_code),
            Some(("carol".to_string(), tc("5+0")))
        );
    }

    // P2
    #[tokio::test]
    async fn closed_invites_have_no_preview() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        assert_eq!(mm.invite_preview("ABCD2345"), None);
        let (used, _a) = host(&mm, "h1", auth::guest("alice"), tc("3+2"));
        let (_, _b) = use_invite(&mm, "f", auth::guest("bob"), &used);
        assert_eq!(mm.invite_preview(&used), None);
        let (cancelled, _c) = host(&mm, "h2", auth::guest("carol"), tc("3+2"));
        mm.leave("h2");
        assert_eq!(mm.invite_preview(&cancelled), None);
    }

    // P3
    #[tokio::test]
    async fn a_gone_host_has_no_preview_and_the_read_removes_nothing() {
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let (code, alice) = host(&mm, "h", auth::guest("alice"), tc("3+2"));
        drop(alice);
        assert_eq!(mm.invite_preview(&code), None);
        assert!(mm.leave("h"), "the preview left the invite in place");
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

    // G1, G4 (plan bot D11, D9b): a bot match starts at once for the one
    // player, under their time control, bypassing the queue; their rejoin
    // token reaches it.
    #[tokio::test]
    async fn a_bot_match_starts_without_the_queue() {
        use shared::protocol::Difficulty;
        let mm = Matchmaker::with_coin(|| true, Storage::none());
        let mut queued = join_on(&mm, "q", "carol", tc("3+2"));
        let (tx, mut rx) = mpsc::channel(64);
        mm.start_bot_match(
            "h".into(),
            auth::guest("alice"),
            tc("3+2"),
            Difficulty::Easy,
            tx,
        );
        assert!(matches!(
            next_event(&mut rx).await,
            SessionEvent::Assigned(..)
        ));
        let token = match next_event(&mut rx).await {
            SessionEvent::ToClient(ServerMessage::MatchStarted {
                time_control,
                opponent_bot,
                opponent_name,
                rejoin_token,
                ..
            }) => {
                assert_eq!(time_control, tc("3+2"));
                assert_eq!(opponent_bot, Some(Difficulty::Easy));
                assert_eq!(opponent_name, "Bot");
                rejoin_token
            }
            _ => panic!("second event must be MatchStarted"),
        };
        assert!(mm.rejoin_handle(&token).is_some());
        assert_still_waiting(&mut queued).await;
    }

    // G3 (plan bot D2): a bot match with an account in it, and its rematch,
    // write nothing to PostgreSQL even when the matchmaker has a database.
    #[tokio::test]
    async fn pg_a_bot_match_and_its_rematch_are_never_recorded() {
        use crate::{game::MatchCommand, storage::test_db::TestDb};
        use shared::protocol::Difficulty;
        let Some(db) = TestDb::fresh().await else {
            return;
        };
        let neo = db.account("neo").await;
        let storage = Storage {
            db: Some(db.pool.clone()),
            redis: None,
        };
        let mm = Matchmaker::with_coin(|| true, storage);
        let (tx, mut rx) = mpsc::channel(512);
        let who = auth::account(neo, "neo".into());
        mm.start_bot_match("h".into(), who, tc("3+2"), Difficulty::Easy, tx);
        let mut handle = None;
        for round in 0..2 {
            loop {
                match next_event(&mut rx).await {
                    SessionEvent::Assigned(h, _) => handle = Some(h),
                    SessionEvent::ToClient(ServerMessage::MatchStarted { .. }) => break,
                    _ => {}
                }
            }
            let h = handle.clone().unwrap();
            h.send(MatchCommand::Resign {
                session_id: "h".into(),
            })
            .await
            .unwrap();
            loop {
                if let SessionEvent::ToClient(ServerMessage::RematchAvailable) =
                    next_event(&mut rx).await
                {
                    break;
                }
            }
            // Give a recording match its chance to write.
            tokio::time::sleep(Duration::from_millis(200)).await;
            let matches: i64 = sqlx::query_scalar("SELECT count(*) FROM matches")
                .fetch_one(&db.pool)
                .await
                .unwrap();
            let played: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM progress WHERE account_id = $1 AND matches_played > 0",
            )
            .bind(neo)
            .fetch_one(&db.pool)
            .await
            .unwrap();
            assert_eq!((matches, played), (0, 0), "round {round}");
            if round == 0 {
                h.send(MatchCommand::OfferRematch {
                    session_id: "h".into(),
                })
                .await
                .unwrap();
            }
        }
        db.close().await;
    }

    // G2 (plan observability): a bot match counts under opponent="bot".
    #[tokio::test(start_paused = true)]
    async fn a_bot_match_is_counted_as_one() {
        use crate::{
            game::MatchCommand,
            metrics::{Metrics, Opponent},
        };
        use shared::protocol::Difficulty;
        let m = Metrics::default();
        let mm = Matchmaker::with_coin(|| true, Storage::none()).metered(m.clone());
        let (tx, mut rx) = mpsc::channel(512);
        mm.start_bot_match(
            "h".into(),
            auth::guest("alice"),
            tc("3+2"),
            Difficulty::Easy,
            tx,
        );
        let handle = match next_event(&mut rx).await {
            SessionEvent::Assigned(h, _) => h,
            _ => panic!("first event must be Assigned"),
        };
        assert_eq!(
            (
                m.matches_live(Opponent::Bot),
                m.matches_live(Opponent::Human)
            ),
            (1, 0)
        );
        handle
            .send(MatchCommand::Resign {
                session_id: "h".into(),
            })
            .await
            .unwrap();
        loop {
            if let SessionEvent::ToClient(ServerMessage::RematchAvailable) =
                next_event(&mut rx).await
            {
                break;
            }
        }
        assert_eq!(
            (
                m.matches_live(Opponent::Bot),
                m.matches_finished(Opponent::Bot)
            ),
            (0, 1)
        );
    }

    // S6 (plan e2e-smoke D3)
    #[tokio::test(start_paused = true)]
    async fn paired_matches_get_the_duel_limit() {
        let mm = Matchmaker::with_coin(|| true, Storage::none()).duel_limit(Duration::from_secs(3));
        let mut a = join(&mm, "a", "alice");
        let mut b = join(&mm, "b", "bob");
        let SessionEvent::Assigned(h, white) = next_event(&mut a).await else {
            panic!("first event must be Assigned");
        };
        let (w, bl) = if white == Color::White {
            ("a", "b")
        } else {
            ("b", "a")
        };
        let square = |s: &str| {
            let s = s.as_bytes();
            shared::chess::Square::new(s[0] - b'a', s[1] - b'1').unwrap()
        };
        let mv = |from: &str, to: &str| shared::chess::ChessMove {
            from: square(from),
            to: square(to),
            promotion: None,
        };
        for (who, m) in [
            (w, mv("e2", "e4")),
            (bl, mv("d7", "d5")),
            (w, mv("e4", "d5")),
        ] {
            h.send(MatchCommand::ProposeMove {
                session_id: who.into(),
                mv: m,
            })
            .await
            .unwrap();
            tokio::task::yield_now().await;
        }
        let from = tokio::time::Instant::now();
        loop {
            match timeout(Duration::from_secs(70), b.recv())
                .await
                .unwrap()
                .unwrap()
            {
                SessionEvent::ToClient(ServerMessage::DuelEnded { reason, .. }) => {
                    assert_eq!(reason, shared::protocol::DuelEndReason::Timeout);
                    break;
                }
                _ => continue,
            }
        }
        // The countdown, then the 3 s limit.
        assert_eq!(
            tokio::time::Instant::now() - from,
            crate::game::DUEL_COUNTDOWN + Duration::from_secs(3)
        );
        drop(a);
    }
}
