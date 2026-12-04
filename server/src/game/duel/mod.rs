//! The duel: everything about one capture's 1v1 fight, behind one interface.
//! It owns the combat rules, the time limit, pause and grace per duelist
//! (rejoin), the duelists' bodies and their inputs. Time is passed in; there
//! is no tokio inside, so it is tested synchronously (`tests.rs`). The match
//! keeps seats, delivery, chess clocks and the board.
//! Plans: docs/plans/capture-duel.md, docs/plans/weapons.md.

use std::collections::VecDeque;

use shared::{
    arena::Arena,
    chess::{ChessMove, Color, Piece, PieceKind},
    movement::{self, AbilityState, MotionState, Trait},
    protocol::{DuelRole, EntityKind, EntityState, InputFrame, PracticeMode, ShotEvent},
    ticks,
    weapons::WeaponKind,
    TICK_DT,
};
use tokio::time::{Duration, Instant};

use crate::services::history::{DuelRecord, DuelistRecord};

use components::{NetId, Player, Transform};
use shared::pose::PoseState;

mod combat;
mod components;

pub use combat::Outcome;
// The bot judges sight with the shots' own maths (plan bot D7).
pub(crate) use combat::{obstacle_distance, EYE_HEIGHT};
use combat::{Combat, Fired, Placed};

/// A duel's time limit (capture-duel D6), counted from the end of its countdown.
pub const DUEL_TIME_LIMIT: Duration = Duration::from_secs(60);
/// The **Duel countdown** opening every duel: both duelists can only aim
/// (plan duel-countdown D1).
pub const DUEL_COUNTDOWN: Duration = Duration::from_secs(3);
/// Grace per duelist per duel (capture-duel D15).
pub const GRACE_PERIOD: Duration = Duration::from_secs(15);
/// Max queued inputs per duelist (≈ 1 s); later ones are dropped.
pub(crate) const MAX_PENDING_INPUTS: usize = ticks(1067) as usize;
/// Most queued inputs one duelist may apply in a tick (plan input-budget D1):
/// the input budget grows by one per tick up to this cap. It covers the
/// client's longest catch-up burst (`MAX_FRAME_S` 0.25 s: 8 frames at 30 Hz,
/// 15 at 60 Hz) with a frame to spare (plan tick-60 D2); revisit it if either
/// changes.
pub(crate) const INPUT_BUDGET_CAP: u8 = ticks(267) as u8;
const _: () = assert!(ticks(267) <= u8::MAX as u32);

/// How long a downed **Target dummy** stays down (plan practice-range D3).
pub const DUMMY_RESPAWN: Duration = Duration::from_secs(2);
/// The dummy's strafe input: 5 m/s of the step's 8 m/s (practice-range D8).
const STRAFE_INPUT: f32 = 0.625;
/// How far the strafing dummy goes either side of its spawn.
const STRAFE_REACH: f32 = 3.0;
/// Below this the strafing dummy counts as blocked (once it was faster).
const STRAFE_STUCK: f32 = 0.5;
/// The dummy's name tag.
pub const DUMMY_NAME: &str = "Target dummy";

/// A practice session's shots, hits and times to kill (practice-range D4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PracticeStats {
    pub shots: u32,
    pub hits: u32,
    pub last_ttk: Option<Duration>,
    pub best_ttk: Option<Duration>,
}

/// What a practice duel adds (practice-range D3, D8).
struct PracticeState {
    mode: PracticeMode,
    /// Strafe direction: +1 or -1 on `move_x`.
    dir: f32,
    /// The dummy reached `STRAFE_STUCK` in the current direction.
    up_to_speed: bool,
    /// Dummy input frames made so far.
    seq: u32,
    down_until: Option<Instant>,
    /// When the dummy took its first hit since it (re)spawned.
    first_hit_at: Option<Instant>,
    last_ttk: Option<Duration>,
    best_ttk: Option<Duration>,
}

/// A player entering the duel.
pub struct Entrant {
    pub side: Color,
    pub name: String,
    pub net_id: u64,
    /// Last input seq already applied for this player (keeps counting across duels).
    pub ack: u32,
}

/// What became due at some instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    /// The time limit ran out.
    Over(Outcome),
    /// `side`'s grace ran out: it loses, whether or not the other side is
    /// away too (plan reconnect D4b).
    Abandoned { side: Color, outcome: Outcome },
}

/// What one tick did.
pub enum Tick {
    /// Everyone's state after the tick, and every shot fired in it.
    Snapshot {
        entities: Vec<EntityState>,
        shots: Vec<ShotEvent>,
    },
    /// Someone reached 0 health (no snapshot for this tick).
    Over(Outcome),
}

/// The duel as one side sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct DuelView {
    pub arena: Arena,
    pub attacker: Piece,
    pub defender: Piece,
    pub entity_id: u64,
    pub spawn_pos: [f32; 3],
    pub spawn_yaw: f32,
    /// Time limit left (the full limit while the countdown runs).
    pub time_left: Duration,
    /// Countdown left: while paused, the countdown the resume will run.
    pub countdown: Duration,
    /// The away side and its grace left, while paused.
    pub waiting: Option<(Color, Duration)>,
    pub weapon: WeaponKind,
    pub enemy_weapon: WeaponKind,
}

/// One side's part in the duel.
struct Seat {
    side: Color,
    entity: hecs::Entity,
    net_id: u64,
    pending: VecDeque<InputFrame>,
    ack: u32,
    /// How many queued inputs the next tick may apply (plan input-budget).
    budget: u8,
    away_since: Option<Instant>,
    grace_left: Duration,
    /// The movement trait of the piece this seat plays (plan traits D3).
    trait_: Trait,
}

pub struct Duel {
    attacker: Piece,
    defender: Piece,
    combat: Combat,
    /// The map the duel is fought in: walls and cover.
    arena: Arena,
    world: hecs::World,
    /// By role: index 0 attacker, 1 defender.
    seats: [Seat; 2],
    /// When the time limit runs out; `None` while paused. While running it
    /// is `fight_at + ` the time limit left (plan duel-countdown D3b).
    ends_at: Option<Instant>,
    /// Time limit left when last paused.
    time_left: Duration,
    /// This duel's whole **Time limit**: `DUEL_TIME_LIMIT` unless `limited`
    /// (plan e2e-smoke D3).
    limit: Duration,
    /// When the countdown ends (or ended). Meaningful only while running
    /// (`ends_at` is `Some`); `back` sets it again on resume.
    fight_at: Instant,
    /// Paused during the countdown: the resume runs it again in full (D4).
    countdown_on_resume: bool,
    /// Bumped at start and at each resume, so the ticker restarts.
    runs: u64,
    /// A **Practice range** session (plan practice-range): no countdown, no
    /// time limit, a dummy defender that respawns.
    practice: Option<PracticeState>,
}

impl Duel {
    /// A capture's duel starts now in `arena`, running, both at their spawns,
    /// with its countdown.
    pub fn start(
        attacker: Piece,
        defender: Piece,
        entrants: [Entrant; 2],
        arena: Arena,
        now: Instant,
    ) -> Self {
        Self::start_seeded(attacker, defender, entrants, arena, now, rand::random())
    }

    /// `start` with the combat's spread seeded (the bot's duel harness,
    /// plan bot D12).
    pub(crate) fn start_seeded(
        attacker: Piece,
        defender: Piece,
        entrants: [Entrant; 2],
        arena: Arena,
        now: Instant,
        seed: u64,
    ) -> Self {
        let mut world = hecs::World::new();
        let mut seats = entrants.map(|e| {
            let role = role_of(e.side, &attacker);
            let piece = match role {
                DuelRole::Attacker => attacker,
                DuelRole::Defender => defender,
            };
            let (pos, yaw) = spawn(&arena, e.side);
            let entity = world.spawn((
                NetId(e.net_id),
                Transform {
                    motion: MotionState::at_rest(pos),
                    yaw,
                },
                // The body pose, stepped once per tick (plan hitbox-pose D5), in its piece's style
                // (plan duel-board-animations D2).
                PoseState::for_piece(piece.kind),
                Player {
                    name: e.name,
                    role,
                    piece,
                },
            ));
            (
                role,
                Seat {
                    side: e.side,
                    entity,
                    net_id: e.net_id,
                    pending: VecDeque::new(),
                    ack: e.ack,
                    budget: INPUT_BUDGET_CAP,
                    away_since: None,
                    grace_left: GRACE_PERIOD,
                    trait_: movement::trait_for(piece.kind),
                },
            )
        });
        if seats[0].0 != DuelRole::Attacker {
            seats.swap(0, 1);
        }
        let [(_, a), (_, d)] = seats;
        Self {
            attacker,
            defender,
            combat: Combat::with_seed(attacker.kind, defender.kind, seed),
            arena,
            world,
            seats: [a, d],
            ends_at: Some(now + DUEL_COUNTDOWN + DUEL_TIME_LIMIT),
            time_left: DUEL_TIME_LIMIT,
            limit: DUEL_TIME_LIMIT,
            fight_at: now + DUEL_COUNTDOWN,
            countdown_on_resume: false,
            runs: 1,
            practice: None,
        }
    }

    /// A practice session from `now` (plan practice-range D1, D7): `name`
    /// plays `piece` as White, the attacker (net id 1); the **Target dummy**
    /// is a black pawn, the defender (net id 2). No countdown, no time limit.
    pub fn practice(piece: PieceKind, name: String, arena: Arena, now: Instant) -> Self {
        let attacker = Piece {
            color: Color::White,
            kind: piece,
        };
        let defender = Piece {
            color: Color::Black,
            kind: PieceKind::Pawn,
        };
        let entrants = [
            Entrant {
                side: Color::White,
                name,
                net_id: 1,
                ack: 0,
            },
            Entrant {
                side: Color::Black,
                name: DUMMY_NAME.into(),
                net_id: 2,
                ack: 0,
            },
        ];
        Self {
            combat: Combat::practice(attacker.kind, defender.kind),
            ends_at: None,
            time_left: Duration::ZERO,
            fight_at: now,
            practice: Some(PracticeState {
                mode: PracticeMode::Static,
                dir: 1.0,
                up_to_speed: false,
                seq: 0,
                down_until: None,
                first_hit_at: None,
                last_ttk: None,
                best_ttk: None,
            }),
            ..Self::start(attacker, defender, entrants, arena, now)
        }
    }

    /// Set the **Target dummy**'s mode (practice only).
    pub fn set_mode(&mut self, mode: PracticeMode) {
        if let Some(p) = &mut self.practice {
            if p.mode != mode {
                p.mode = mode;
                p.up_to_speed = false;
            }
        }
    }

    /// The practice session's stats; `None` for a real duel.
    pub fn practice_stats(&self) -> Option<PracticeStats> {
        let p = self.practice.as_ref()?;
        let count = self.combat.shot_count(DuelRole::Attacker);
        Some(PracticeStats {
            shots: count.shots,
            hits: count.hits,
            last_ttk: p.last_ttk,
            best_ttk: p.best_ttk,
        })
    }

    /// Practice, before the inputs: respawn a dummy that is due, and queue
    /// the dummy's own frame (D3b, D8).
    fn drive_dummy(&mut self, match_tick: u64, now: Instant) {
        let Some(p) = &mut self.practice else {
            return;
        };
        let dummy = &mut self.seats[DuelRole::Defender.index()];
        if p.down_until.is_some_and(|at| now >= at) {
            p.down_until = None;
            p.first_hit_at = None;
            p.dir = 1.0;
            p.up_to_speed = false;
            dummy.pending.clear();
            self.combat.revive(DuelRole::Defender);
            let (pos, yaw) = spawn(&self.arena, Color::Black);
            if let Ok((t, pose)) = self
                .world
                .query_one_mut::<(&mut Transform, &mut PoseState)>(dummy.entity)
            {
                t.motion = MotionState::at_rest(pos);
                t.yaw = yaw;
                *pose = PoseState::default();
            }
        }
        if p.down_until.is_some() {
            dummy.pending.clear();
            return;
        }
        let [white, black] = self.arena.spawns;
        let (spawn_pos, yaw) = (black, spawn_yaw(black, white));
        let (pos, vel) = match self.world.get::<&Transform>(dummy.entity) {
            Ok(t) => (t.motion.pos, t.motion.vel),
            Err(_) => return,
        };
        let move_x = match p.mode {
            PracticeMode::Static => 0.0,
            PracticeMode::Strafe => {
                // Its right, as the movement step turns `move_x` (D8).
                let right = (yaw.cos(), -yaw.sin());
                let offset = (pos[0] - spawn_pos[0]) * right.0 + (pos[2] - spawn_pos[2]) * right.1;
                // Speed along the current direction.
                let ahead = (vel[0] * right.0 + vel[2] * right.1) * p.dir;
                let at_reach = offset * p.dir >= STRAFE_REACH;
                let blocked = p.up_to_speed && ahead < STRAFE_STUCK;
                if at_reach || blocked {
                    p.dir = -p.dir;
                    p.up_to_speed = false;
                } else if ahead >= STRAFE_STUCK {
                    p.up_to_speed = true;
                }
                p.dir * STRAFE_INPUT
            }
        };
        p.seq += 1;
        let frame = InputFrame {
            move_x,
            view_tick: match_tick,
            ..InputFrame::neutral(p.seq, yaw, 0.0)
        };
        if frame.seq > dummy.ack {
            dummy.pending.push_back(frame);
        }
    }

    fn seat(&self, side: Color) -> &Seat {
        &self.seats[role_of(side, &self.attacker).index()]
    }

    fn seat_mut(&mut self, side: Color) -> &mut Seat {
        &mut self.seats[role_of(side, &self.attacker).index()]
    }

    fn paused(&self) -> bool {
        self.seats.iter().any(|s| s.away_since.is_some())
    }

    /// Queue `side`'s input for the next tick; dropped while paused, if
    /// already acknowledged, or when the queue is full.
    pub fn input(&mut self, side: Color, frame: InputFrame) {
        if self.paused() {
            return;
        }
        let seat = self.seat_mut(side);
        if frame.seq > seat.ack && seat.pending.len() < MAX_PENDING_INPUTS {
            seat.pending.push_back(frame);
        }
    }

    /// `side`'s connection is gone: pause (time limit frozen, inputs
    /// dropped). `false` if it was already away.
    pub fn away(&mut self, side: Color, now: Instant) -> bool {
        if self.seat(side).away_since.is_some() {
            return false;
        }
        self.seat_mut(side).away_since = Some(now);
        for s in &mut self.seats {
            s.pending.clear();
        }
        if self.ends_at.is_some() {
            self.time_left = self.time_left_at(now);
            self.countdown_on_resume = now < self.fight_at;
            self.ends_at = None;
        }
        true
    }

    /// A new session plays `side` (rejoin, or takeover of a seated one): its
    /// grace is charged for the time away, its inputs count from 1 again, its
    /// input budget is full (its weapon keeps its state). The duel resumes
    /// once nobody is away.
    pub fn back(&mut self, side: Color, now: Instant) {
        let seat = self.seat_mut(side);
        if let Some(since) = seat.away_since.take() {
            seat.grace_left = seat.grace_left.saturating_sub(now - since);
        }
        seat.ack = 0;
        seat.budget = INPUT_BUDGET_CAP;
        seat.pending.clear();
        if !self.paused() && self.ends_at.is_none() {
            let countdown = if self.countdown_on_resume {
                DUEL_COUNTDOWN
            } else {
                Duration::ZERO
            };
            self.countdown_on_resume = false;
            self.fight_at = now + countdown;
            self.ends_at = Some(self.fight_at + self.time_left);
            self.runs += 1;
        }
    }

    /// The same duel with a **Time limit** of `limit` instead of the game's
    /// (the `DUEL_TIME_LIMIT_SECS` setting, plan e2e-smoke D3); call it right
    /// after `start`, before the duel has run.
    pub fn limited(mut self, limit: Duration) -> Self {
        self.ends_at = Some(self.fight_at + limit);
        self.time_left = limit;
        self.limit = limit;
        self
    }

    /// How long the duel has been fought at `now`: the time limit used up,
    /// so pauses never count and it stops at the limit (plan duel-detail D8).
    pub fn fought(&self, now: Instant) -> Duration {
        self.limit.saturating_sub(self.time_left_at(now))
    }

    /// The time limit left at `now`: the full limit while counting down,
    /// frozen while paused.
    fn time_left_at(&self, now: Instant) -> Duration {
        match self.ends_at {
            Some(at) => at.saturating_duration_since(now).min(self.limit),
            None => self.time_left,
        }
    }

    /// The countdown left at `now`; while paused, the one the resume will run.
    fn countdown_at(&self, now: Instant) -> Duration {
        match self.ends_at {
            Some(_) => self.fight_at.saturating_duration_since(now),
            None if self.countdown_on_resume => DUEL_COUNTDOWN,
            None => Duration::ZERO,
        }
    }

    /// This duel's **Duel record**, ended at `now` with `outcome`; `mv` is
    /// the capture it decides (plan duel-detail D1, D9).
    pub fn record(&self, mv: ChessMove, outcome: Outcome, now: Instant) -> DuelRecord {
        let healths = [outcome.attacker_health, outcome.defender_health];
        let duelists = [DuelRole::Attacker, DuelRole::Defender].map(|role| {
            let count = self.combat.shot_count(role);
            DuelistRecord {
                health: healths[role.index()],
                shots: count.shots,
                hits: count.hits,
            }
        });
        DuelRecord {
            mv,
            arena: self.arena.name.clone(),
            attacker: self.attacker,
            defender: self.defender.kind,
            winner: outcome.winner,
            reason: outcome.reason,
            duration_ms: u32::try_from(self.fought(now).as_millis()).unwrap_or(u32::MAX),
            duelists,
        }
    }

    /// The ticker runs only while nobody is away.
    pub fn ticking(&self) -> bool {
        self.ends_at.is_some() || self.practice.is_some()
    }

    /// Changes whenever the ticker must restart (start, resume), so the
    /// first snapshot after it is immediate.
    pub fn runs(&self) -> u64 {
        self.runs
    }

    /// The next instant something becomes due: the time limit, or the
    /// earliest grace expiry.
    pub fn deadline(&self) -> Option<Instant> {
        if self.practice.is_some() {
            return None;
        }
        self.seats
            .iter()
            .filter_map(|s| s.away_since.map(|since| since + s.grace_left))
            .chain(self.ends_at)
            .min()
    }

    /// What is due at `now`, if anything: a grace expiry first, then the
    /// time limit.
    pub fn due(&self, now: Instant) -> Option<Due> {
        if self.practice.is_some() {
            return None;
        }
        let expired = self.seats.iter().find_map(|s| {
            let since = s.away_since?;
            (now >= since + s.grace_left).then_some(s.side)
        });
        if let Some(side) = expired {
            let outcome = self.combat.abandoned(role_of(side, &self.attacker));
            return Some(Due::Abandoned { side, outcome });
        }
        match self.ends_at {
            Some(at) if now >= at => Some(Due::Over(self.combat.timeout())),
            _ => None,
        }
    }

    /// One fixed tick (only while running): move both duelists by their
    /// queued inputs, as many as each one's input budget allows, shoot, and
    /// report. `match_tick` is the tick the snapshots carry; hit detection
    /// rewinds to it (plan lag-compensation). Before `fight_at` (the
    /// countdown) inputs only aim (plan duel-countdown D2).
    pub fn tick(&mut self, match_tick: u64, now: Instant) -> Tick {
        self.drive_dummy(match_tick, now);
        let aim_only = now < self.fight_at;
        let mut bodies = [Placed::default(); 2];
        let mut frames: [Vec<Fired>; 2] = Default::default();
        for (i, seat) in self.seats.iter_mut().enumerate() {
            seat.budget = (seat.budget + 1).min(INPUT_BUDGET_CAP);
            frames[i] = apply_inputs(&mut self.world, seat, &self.arena, aim_only);
            // The pose steps once per tick, after all of this tick's inputs,
            // also when none applied (plan hitbox-pose D5).
            if let Ok((t, pose)) = self
                .world
                .query_one_mut::<(&Transform, &mut PoseState)>(seat.entity)
            {
                bodies[i] = Placed {
                    feet: t.motion.pos,
                    yaw: t.yaw,
                    pose: pose.step(&t.motion, t.yaw),
                };
            }
        }
        let step = self.combat.tick(
            match_tick,
            bodies,
            [&frames[0], &frames[1]],
            &self.arena.boxes,
            &self.arena.ramps,
        );
        if let Some(outcome) = step.outcome {
            return Tick::Over(outcome);
        }
        if let Some(p) = &mut self.practice {
            let hit_dummy = step
                .shots
                .iter()
                .any(|s| s.shooter == DuelRole::Attacker && s.hit);
            if hit_dummy && p.first_hit_at.is_none() {
                p.first_hit_at = Some(now);
            }
            if step.downed == Some(DuelRole::Defender) {
                let ttk = now - p.first_hit_at.unwrap_or(now);
                p.last_ttk = Some(ttk);
                p.best_ttk = Some(p.best_ttk.map_or(ttk, |b| b.min(ttk)));
                p.down_until = Some(now + DUMMY_RESPAWN);
            }
        }
        let net_id = |role: DuelRole| self.seats[role.index()].net_id;
        let shots = step
            .shots
            .iter()
            .map(|s| ShotEvent {
                shooter: net_id(s.shooter),
                origin: s.origin,
                dir: s.dir,
                hit: s.hit.then(|| net_id(s.shooter.opposite())),
                damage: s.damage,
                length: s.length,
            })
            .collect();
        Tick::Snapshot {
            entities: self.entities(),
            shots,
        }
    }

    /// Last input seq applied for `side`.
    pub fn ack(&self, side: Color) -> u32 {
        self.seat(side).ack
    }

    /// The duel as `side` sees it at `now`.
    pub fn view(&self, side: Color, now: Instant) -> DuelView {
        let (spawn_pos, spawn_yaw) = spawn(&self.arena, side);
        let me = role_of(side, &self.attacker);
        DuelView {
            arena: self.arena.clone(),
            attacker: self.attacker,
            defender: self.defender,
            entity_id: self.seat(side).net_id,
            spawn_pos,
            spawn_yaw,
            time_left: self.time_left_at(now),
            countdown: self.countdown_at(now),
            waiting: self.seats.iter().find_map(|s| {
                s.away_since
                    .map(|since| (s.side, s.grace_left.saturating_sub(now - since)))
            }),
            weapon: self.combat.weapon(me),
            enemy_weapon: self.combat.weapon(me.opposite()),
        }
    }

    /// `entities` as `side` may see them (plan hide-enemy-state D1): its
    /// own entity complete (it reconciles from it, ADR-0007); the enemy's
    /// trait state, ammo and reload state replaced by defaults, so a client
    /// cannot read when the enemy's trait is ready or its magazine empty. Its
    /// position, motion, yaw, health and name stay (shown or derivable).
    pub fn visible_to(&self, side: Color, entities: &[EntityState]) -> Vec<EntityState> {
        let own = self.seat(side).net_id;
        entities
            .iter()
            .map(|e| {
                if e.id == own {
                    return e.clone();
                }
                let EntityKind::Player { name, health, .. } = &e.kind;
                EntityState {
                    kind: EntityKind::Player {
                        name: name.clone(),
                        health: *health,
                        ammo: 0,
                        reloading: false,
                    },
                    ability: AbilityState::default(),
                    ..e.clone()
                }
            })
            .collect()
    }

    /// Every duelist's networked state.
    fn entities(&self) -> Vec<EntityState> {
        let mut out = Vec::new();
        for (_, (id, t, pose, player)) in self
            .world
            .query::<(&NetId, &Transform, &PoseState, &Player)>()
            .iter()
        {
            // A downed dummy is out of the world until it respawns (D3b).
            if self.combat.is_down(player.role) {
                continue;
            }
            let v = self.combat.view(player.role);
            out.push(EntityState {
                id: id.0,
                kind: EntityKind::Player {
                    name: player.name.clone(),
                    health: v.health,
                    ammo: v.ammo,
                    reloading: v.reloading,
                },
                pos: t.motion.pos,
                vel: t.motion.vel,
                on_ground: t.motion.on_ground,
                ability: t.motion.ability,
                yaw: t.yaw,
                pose: pose.pose(),
            });
        }
        out
    }
}

/// `side`'s role in a duel whose attacking piece is `attacker`.
fn role_of(side: Color, attacker: &Piece) -> DuelRole {
    if side == attacker.color {
        DuelRole::Attacker
    } else {
        DuelRole::Defender
    }
}

/// `side`'s **Spawn** in `arena` (White's first), facing the other one
/// (plan map-pool D5).
fn spawn(arena: &Arena, side: Color) -> ([f32; 3], f32) {
    let [white, black] = arena.spawns;
    match side {
        Color::White => (white, spawn_yaw(white, black)),
        Color::Black => (black, spawn_yaw(black, white)),
    }
}

/// The yaw at `from` that looks at `to`: a yaw looks along (-sin, -cos) on
/// the floor. `+ 0.0` turns a -0 into 0, so straight up +z is PI, not -PI.
fn spawn_yaw(from: [f32; 3], to: [f32; 3]) -> f32 {
    (-(to[0] - from[0]) + 0.0).atan2(-(to[2] - from[2]) + 0.0)
}

/// Apply one seat's queued inputs, in order, one movement step each, at most
/// its input budget of them (spent as they apply); the rest wait for later
/// ticks. Returns each applied frame for combat, with the feet after its step
/// (plan per-frame-fire D5). A frame with a non-finite value is acknowledged
/// and stepped as a neutral input (no movement, jump, aim change, fire or
/// reload), so it can never put a NaN into the world and gravity never skips
/// a tick (plan D6); it still steps the weapon, as on the client. With
/// `aim_only` (the countdown) a finite frame is stepped as a neutral one that
/// keeps its aim (plan duel-countdown D2).
fn apply_inputs(
    world: &mut hecs::World,
    seat: &mut Seat,
    arena: &Arena,
    aim_only: bool,
) -> Vec<Fired> {
    let (boxes, ramps, trait_) = (&arena.boxes, &arena.ramps, seat.trait_);
    let Ok(mut t) = world.get::<&mut Transform>(seat.entity) else {
        seat.pending.clear();
        return Vec::new();
    };
    let mut applied = Vec::new();
    while seat.budget > 0 {
        let Some(input) = seat.pending.pop_front() else {
            break;
        };
        seat.budget -= 1;
        seat.ack = input.seq;
        let values = [input.move_x, input.move_z, input.yaw, input.pitch];
        let input = if !values.iter().all(|v| v.is_finite()) {
            InputFrame::neutral(input.seq, t.yaw, 0.0)
        } else if aim_only {
            InputFrame::neutral(input.seq, input.yaw, input.pitch)
        } else {
            input
        };
        t.motion = movement::step(t.motion, &input, TICK_DT, boxes, Some(trait_), ramps);
        t.yaw = input.yaw;
        applied.push(Fired {
            yaw: input.yaw,
            pitch: input.pitch,
            fire: input.fire,
            reload: input.reload,
            view_tick: input.view_tick,
            feet: t.motion.pos,
        });
    }
    applied
}

#[cfg(test)]
mod tests;
