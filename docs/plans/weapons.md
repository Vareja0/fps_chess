# Plan: weapon tiers, firing, hit detection and health

Issue: #8. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Weapon**, **Weapon tier**, **Piece value**, **Magazine**, **Reload**,
**Shot**, **Hit**, **Health**, **Duel**, **Duelist**, **Attacker**, **Defender**), [docs/game-design.md](../game-design.md)
("Weapon tiers"), [capture-duel plan](capture-duel.md) (D-numbers prefixed `CD-`: placeholder gun CD-D1, simultaneous
resolution CD-D4/D5, duel ticks CD-D30), [ADR-0001](../adr/0001-authoritative-rust-server-fixed-tick.md) (authoritative
server), [ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md) (hand mirror).

## Goal

Replace #7's placeholder gun with one weapon per piece kind, by tier: data-driven stats (damage, fire interval, spread,
range falloff, magazine, reload), enforced by the server's hitscan. Clients get health, ammo and shot/hit events and
draw muzzle flash, tracers and hit markers; they never report hits.

## Out of scope

- Lag compensation (#11): shots test the target's current server position.
- Headshots, movement-dependent spread, recoil, sounds, gun models, weapon switching.
- Movement traits (#14).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Tier table** (Q1), in `shared/src/weapons.rs` as one `const` table, all values _tuning_. Ticks at 30 Hz; spread is the cone **half-angle**; falloff: `t = clamp((d − near) / (far − near), 0, 1)`, multiplier `1 − t × (1 − min)` (exactly `min` at and beyond `far`). Words: a **trigger pull** fires the weapon once, using one magazine round, and releases `pellets` **shots** (glossary Shot); "pull" and "pellet" are code-only words. |

| Piece | Weapon | Tier | Damage per shot | Shots per trigger | Interval (ticks) | Spread | Falloff near→far, min | Magazine | Reload (ticks) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Pawn | Pistol | 1 | 15 | 1 | 12 | 0.25° | 15→40, 0.5 | 8 | 45 |
| Knight | Shotgun | 2 | 8 | 8 pellets | 27 | 6° | 6→20, 0.2 | 5 | 75 |
| Bishop | SMG | 2 | 9 | 1 | 3 | 1.8° | 12→35, 0.5 | 30 | 60 |
| Rook | Assault rifle | 3 | 14 | 1 | 4 | 0.9° | 25→60, 0.6 | 25 | 66 |
| Queen | Heavy (LMG) | 4 | 18 | 1 | 4 | 1.2° | 30→70, 0.7 | 60 | 105 |
| King | Assault rifle | 3 | (same weapon as rook) | | | | | | |

| # | Decision |
| --- | --- |
| D2 | `WeaponKind` = `pistol | shotgun | smg | assault_rifle | heavy`; `weapon_for(PieceKind) -> WeaponKind` (king and rook → `assault_rifle`); `stats(WeaponKind) -> &'static WeaponStats`. The weapon a duelist uses is decided by the piece it duels as (`MoveKind::Capture { attacker, defender }`: a promoting pawn duels with the pistol). |
| D3 | Fire mode (Q2): all automatic. Each duel tick, after movement, a duelist whose latest applied frame has `fire`, is not reloading, has ammo, and is ready (`duel_tick ≥ ready_at`) makes one trigger pull: `ready_at = duel_tick + interval`, magazine − 1, and `pellets` shots. Ready on duel tick 1 (as CD-D3). |
| D4 | Reload (Q3): `InputFrame` gains `reload: bool` (`#[serde(default)]`, R key). `reload` is an **edge**, not a held state: a tick's reload request is the OR of `reload` over every frame applied that tick (non-finite frames are dropped, so their `reload` is too), and it is consumed by that tick (not carried in the persisting trigger). A request starts a reload if the magazine is not full and no reload runs; otherwise it is ignored. A reload also starts automatically **on the tick of the pull that empties the magazine**, fire held or not. A reload started on duel tick n ends at tick n + `reload_ticks`, at the start of that tick's shooting step, with a full magazine (so a held trigger fires on tick n + `reload_ticks` if ready). No firing while reloading; no cancel. The snapshot of tick n already shows `ammo` 0 / `reloading` true. Timers count duel ticks, so they freeze while a duel is paused (CD-D14). Full magazine, no reload, at every duel start. |
| D5 | Shot direction (Q6): base direction `f` from yaw/pitch (CD-D2); the shot frame's `up` is the camera up vector (world Y rotated by the same yaw/pitch) and `right = f × up`. Single-shot weapons: a direction uniform by solid angle in the cone of half-angle `spread` around `f` (`cos θ` uniform in [cos spread, 1], azimuth uniform in [0, 2π)), from the duel's RNG: `rand::rngs::StdRng` seeded at duel start from `rand::random()`; `Duel::with_seed(attacker, defender, seed: u64)` for tests (`StdRng::seed_from_u64`). Shotgun: fixed pattern, no randomness: 1 pellet on `f` and 7 at exactly `spread` from `f`, at azimuths k × 360°/7 (k = 0..6) measured from `up` towards `right`. |
| D6 | Damage (Q7): each shot that hits deals `max(1, round(damage × falloff(d)))`, `d` = 3D distance from the shooter's eye to the target's eye (target position + `EYE_HEIGHT`). `shot_damage(stats, d) -> u32` is a pure function in `weapons.rs`. All shots of a tick resolve together, damage summed, health saturating at 0 (CD-D4); both at 0 → defender (CD-D5). |
| D13 | `Duel::tick(attacker_pos, defender_pos) -> DuelStep { shots: Vec<Shot>, outcome: Option<Outcome> }`, `Shot { shooter: DuelRole, origin: [f32;3], dir: [f32;3], hit: bool, damage: u32 }`. `Match` maps roles to net ids for `ShotEvent` (`hit: Some(target's net id)` when `hit`). `Duel::view(role) -> DuelistView { health, ammo, reloading }`; `systems::snapshot` takes `Fn(DuelRole) -> DuelistView` (replaces the health closure). `apply_inputs` returns the last applied frame and whether any applied frame had `reload`; `Duel::aim(role, frame, reload_requested)` stores the frame (persisting) and ORs the request into a per-duelist pending flag that `tick()` consumes and clears; a tick with no applied frame has no request. `Duel::release(role)` (rejoin) clears the trigger and any pending request. The display name of `heavy` is "LMG" everywhere. |
| D7 | Hitscan per shot: `hits(from, dir: [f32;3], target)` (was yaw/pitch) with the same CD-D1 hitbox and non-finite guards (now on `dir`, `from`, `target`); `aim_dir(yaw, pitch) -> [f32;3]` gives the base direction. Existing `hits` tests migrate to `aim_dir` in slice 3. Infinite range (falloff only lowers damage). |
| D14 | Order inside a duel tick, per duelist: (1) a reload that is due completes (full magazine); (2) the tick's reload request is handled (starts a reload if allowed); (3) fire: only if not reloading — so a reload started in step 2 blocks this tick's pull; (4) a pull that empties the magazine starts the automatic reload. Then damage of both duelists resolves together (CD-D4). |
| D15 | `WeaponStats { tier: u8, damage: u32, pellets: u32, interval_ticks: u32, spread_deg: f32, near: f32, far: f32, min: f32, magazine: u32, reload_ticks: u32 }`; `falloff(&WeaponStats, d: f32) -> f32`, `shot_damage(&WeaponStats, d: f32) -> u32`. |
| D8 | Events (Q4): `Snapshot` gains `shots: Vec<ShotEvent>` for that tick, `ShotEvent { shooter: NetId, origin: [f32;3] (eye), dir: [f32;3] (unit), hit: Option<NetId>, damage: u32 (0 on a miss) }`, one per shot. `EntityKind::Player` gains `ammo: u32`, `reloading: bool`. A deciding tick sends no snapshot (CD-D5), so its shots are not sent; `DuelEnded` carries the final healths. |
| D9 | Client knowledge (Q5): `PhaseView::Duel` gains `weapon: WeaponView` (own) and `enemy_weapon: WeaponView`, `WeaponView { kind: WeaponKind, interval_ticks: u32, magazine: u32, reload_ticks: u32 }` (every duel-phase `MatchState`, so a rejoin gets them too). The client keeps no copy of the stats table; display names come from `kind` in `client/src/ui/text.ts`. |
| D10 | Client (Q8): own fire is drawn immediately on the client's own timing: a pure `client/src/game/weapon.ts` `WeaponModel` built from the `WeaponView` on each duel-start (and rejoin) `MatchState`, stepped once per sampled input frame (client tick 1 = the first frame sampled after that state) with the same rules as D3/D4. Each own-player snapshot `sync(ammo, reloading)` overrides ammo and the reloading flag (a reload the server started begins a local countdown of `reload_ticks`; one the server ended clears it); the interval timer is local only. Paused duels sample no frames (no stepping). Effects: muzzle flash (brief light at the camera) and a tracer along the aim. Enemy shots: tracers from snapshot `shots` whose `shooter` is not me. Tracers: hit → from origin to the target's chest; miss → fixed 60 m. Hit marker: once per snapshot that has any `hit` shot from me (pellets don't flash 8 times). HUD: weapon name (from `kind`), `ammo/magazine`, `Reloading…`. The R key sends `reload: true` on exactly one frame per key press (keydown edge), so holding R does not keep requesting. No recoil, sounds, gun models. Effects are checked manually (C1) by design. |
| D11 | Design doc: the "Weapon tiers" section gets the final D1 table (marked _tuning_). |
| D12 | #7's `SHOT_DAMAGE` / `FIRE_COOLDOWN_TICKS` placeholder constants are removed; `Duel::new()` becomes `Duel::new(attacker: PieceKind, defender: PieceKind)` (seeded from `rand`). |

## Wire protocol (`shared/src/protocol.rs` ↔ `client/src/net/protocol.ts`)

```text
InputFrame             + reload: bool (default false)
EntityKind::Player     + ammo: u32, reloading: bool
Snapshot               + shots: [{shooter, origin, dir, hit: NetId|null, damage}]
PhaseView::Duel        + weapon: WeaponView, enemy_weapon: WeaponView
WeaponView             {kind: "pistol"|"shotgun"|"smg"|"assault_rifle"|"heavy", interval_ticks, magazine, reload_ticks}
```

## Expected behaviours (test cases)

Shared (`shared/src/weapons.rs`, `protocol.rs`):

- W1. `weapon_for`: pawn → pistol, knight → shotgun, bishop → smg, rook → assault_rifle, queen → heavy, king → assault_rifle.
- W2. Tiers follow piece value: tier(pistol)=1 < tier(shotgun)=tier(smg)=2 < tier(assault_rifle)=3 < tier(heavy)=4.
- W3. `falloff`: assault rifle at 10 m → 1.0, at 25 m → 1.0, at 42.5 m → 0.8, at 60 m and 100 m → 0.6.
- W4. Every stat is positive; shotgun `pellets` = 8, all others 1.
- W3b. `falloff(pistol, 40.0) == 0.5` exactly, and `shot_damage(pistol, 40.0) == 8`.
- W5. `shot_damage`: rook at 5 m → 14; at 60 m → round(14 × 0.6) = 8; shotgun at 40 m → round(8 × 0.2) = 2; never below 1.
- P1. `{"type":"input",…,"fire":false}` without `reload` parses with `reload: false`; with `"reload":true` parses true.
- P2. Duel phase JSON has `weapon` and `enemy_weapon` objects with exactly `kind`, `interval_ticks`, `magazine`, `reload_ticks`.
- P3. Snapshot JSON has `shots` (array; a shot has `shooter, origin, dir, hit, damage`); player kind has `ammo` and `reloading`.

Duel module (`server/src/game/duel.rs`, pure). Unless stated, the target sends no input and starts at 100 health. Tests that need every shot to hit aim at the target's **chest** (1.0 m above
its feet) at close range, where the spread cone stays inside the hitbox for any seed:

- U1. Each role gets its piece's weapon: `Duel::new(pawn, queen)` → attacker ammo 8, defender ammo 60.
- U2. Fire-rate limit: rook (interval 4) holding fire at a target 5 m away shoots on duel ticks 1, 5, 9, …; 7 pulls in 25 ticks.
- U3. Damage applied: one rook shot at 5 m → target health 86.
- U4. Shotgun: one pull at 3 m aimed at the chest of a knight → 8 shots, all hit (pattern within its hitbox at 3 m; a pawn's upper body is narrower than the ring since per-piece hitboxes), 64 damage; at 40 m most pellets miss (only the centre one can hit) and damage per hit is round(8 × 0.2) = 2.
- U5. Magazine (target at the 40 m spawn, chest aim, 8 damage per hit, defender sends nothing): pistol with fire held pulls on ticks 1, 13, …, 85 (8 pulls); the reload starts on tick 85 (ammo 0, reloading); nothing fires on ticks 86–129; on tick 130 (85 + 45) the magazine is full and the next pull fires (ready since tick 97).
- U6. Manual reload: rook fires 3 shots, a `reload` frame starts a reload (ammo 22 → 25 after 66 ticks); `reload` with a full magazine does nothing; no shot while reloading even with `fire` held.
- U7. Death ends the duel: queen (attacker) vs pawn at close range, fire held → `Outcome { attacker, eliminated, 100, 0 }` on the tick health reaches 0 (6 hits of 18 → tick 21).
- U8. Spread is seeded: two duels with the same seed and inputs produce identical shot directions; different seeds differ; every random direction is within `spread` of the aim.
- U8b. Pistol cone fits a pawn's hitbox at the spawns (0.25°: 0.17 m at 40 m, under the pawn's narrowest 0.20 m): 1000 seeded pistol shots from (0,0,−20) at the chest of (0,0,20) all hit (so match tests may rely on it).
- U8c. Shotgun pattern: 8 unit directions; the first equals the aim; the other 7 are each exactly `spread` (± 1e-5 rad) from the aim; the second points up (positive dot with `up`).
- U9. Shot events: `tick()` returns the tick's shots (`shooter` role, origin = eye, unit dir, `hit`, damage; damage 0 on a miss).
- U10b. Same-tick order (D14): a reload request and a held trigger on a tick with ammo 3 → the reload starts and that tick fires nothing; a reload due on tick n with the trigger held → tick n fires.
- U10. Reload requests: a `reload` frame followed by frames without it → exactly one reload; a `reload` on the first of 3 frames applied in one tick → reload starts that tick; a request while reloading or with a full magazine → ignored (no second reload, nothing queued); a `reload` frame with a NaN value → nothing.

Match (`#[tokio::test(start_paused = true)]`):

- G1. Duel start `MatchState`: white pawn attacker (e4xd5) → white's `weapon.kind` "pistol", `enemy_weapon.kind` "pistol"; a FEN where a white queen captures a black knight → white `heavy`, black `shotgun`; first snapshot: ammo 60 / 5, `reloading` false.
- G2. Shots in snapshots: white fires at black's chest from the spawns (pitch = −atan(0.7 / 40)) → a snapshot has a `shots` entry with `shooter` = white's net id, `hit` = black's, `damage` = pistol damage after falloff at 40 m (round(15 × 0.5) = 8 → black health 92).
- G3. Server enforces the rate: from the duel's first tick, white sends 10 `fire` frames before each of duel ticks 1..12 (under the 32-frame pending cap) → shots appear only on tick 1: exactly 1 shot over ticks 1..12 (pistol interval 12).
- G4. Server enforces magazine/reload: with `fire` held, the pistol fires 8 shots (last one on duel tick 85); snapshots show `reloading` true and no shots through tick 129; tick 130 has a shot and `ammo` 7. Variant: `fire` released after tick 85 → after the reload the snapshot shows `ammo` 8, `reloading` false.
- G5. The client cannot report hits: a protocol test matches `ClientMessage` exhaustively (no wildcard) and lists every variant, so adding one (e.g. a hit report) fails to compile until reviewed; `InputFrame` has only `seq, move_x, move_z, yaw, pitch, fire, reload`.
- #7 match tests that relied on the placeholder gun (20 damage, 8-tick cooldown, 5 hits) are updated to the pawn pistol at 40 m aimed at the chest (8 damage after falloff, interval 12, 13 hits with a reload after 8) or to FEN positions with stronger pieces, keeping their intent. Their `trigger` helper aims at the chest (pitch −atan(0.7 / 40)).

Client (Vitest, pure `client/src/game/weapon.ts`, `client/src/input/latch.ts`, `client/src/ui/text.ts`):

- T0. Pure `Latch` in `client/src/input/latch.ts`: `press()` (keydown) then `take()` on 5 sampled frames → true, false, false, false, false; `controls.ts` uses it for R.
- T1. `WeaponModel` from a `WeaponView`: `trigger(fire, reload)` per tick returns whether it fired; fires on ticks 1, 1+interval, …; stops at an empty magazine and reloads for `reload_ticks`; `sync(ammo, reloading)` from a snapshot overrides local state.
- T2. `weaponHud({ kind, ammo, magazine, reloading })` → `Pistol 8/8`, reloading → `Pistol Reloading…`; names: Pistol, Shotgun, SMG, Assault rifle, LMG.
- Manual C1: two tabs: muzzle flash and tracer on click, enemy tracers, hit marker on a hit, ammo counts down, R reloads, a queen kills a pawn much faster than the reverse.

## Edge cases and errors

- Frames with non-finite values are already dropped (capture-duel review fix); `reload` on such a frame is dropped too.
- Rejoin releases the trigger (CD-D19); magazine and reload state are kept.
- A pause freezes fire and reload timers (duel ticks).
- Magazine 0 and `fire` held: one reload starts, then firing resumes automatically when it ends (trigger still held).
- A shotgun pull at point blank where the shooter's eye is inside the target's cylinder: every pellet hits.
- Snapshots dropped for a stalled client lose their shot events (cosmetic only); the next snapshot still carries ammo, reloading and health.
- Timeout and abandoned duels: `DuelEnded` health fields unchanged in meaning.
- The killing tick sends no snapshot (CD-D5), so the killing shot has no tracer or hit marker; `DuelEnded` follows at once. Known cosmetic gap.
- The client `WeaponModel` is approximate (the server may apply 0..N frames per tick; the trigger persists across ticks); `sync` corrects ammo and reloading, not the interval timer.
- A `reload` frame can be lost (dropped non-finite frame, or the pending queue full at 32); the player presses R again.
- The shotgun pattern at 3 m sits about 0.315 m off the aim, inside the knight's 0.48 m hitbox; U4 relies on that.
- Spreads tightened with per-piece hitboxes (`shared/src/hitbox.rs`): pistol 0.5→0.25°, SMG 3→1.8°, rifle 1.5→0.9°, LMG 2→1.2°; shotgun pattern unchanged.

## Affected files

- `shared/src/weapons.rs` (new), `shared/src/lib.rs`, `shared/src/protocol.rs`; `client/src/net/protocol.ts`.
- `server/src/game/duel.rs` (weapons, magazine, reload, RNG, shot events), `server/src/game/mod.rs` (duel built from pieces, weapon views, snapshot shots), `server/src/game/systems.rs` (player ammo/reloading in snapshots), `server/src/game/tests.rs`.
- `client/src/game/weapon.ts` (new) + test, `client/src/input/latch.ts` (new) + test, `client/src/input/controls.ts` (R), `client/src/ui/text.ts`, `client/src/ui/hud.ts`, `client/src/render/scene.ts` (muzzle flash, tracers, hit marker), `client/src/main.ts`.
- Docs: `docs/game-design.md` (D11), `docs/architecture/README.md`, `CLAUDE.md` current-code line.

## Implementation order (vertical slices)

Each slice: tests first, `cargo test --workspace`, clippy, fmt, `npm test`, `npm run build`, commit.

1. **Weapon table**: `shared/src/weapons.rs`: W1–W5.
2. **Protocol**: `reload`, `ammo`/`reloading`, `shots`, `WeaponView`: P1–P3. Existing `InputFrame` literals (server tests, `movement.rs` tests, `duel.rs` tests) gain `reload: false`. Placeholders until later slices: `shots` empty, `ammo` 0, `reloading` false, both `WeaponView`s from the pistol's stats.
3a. **Per-piece weapons, no spread or magazine yet**: `Duel::new(attacker, defender)` / `with_seed`, `DuelStep`, `hits(from, dir, target)` + `aim_dir`, per-weapon interval and damage with falloff (shotgun: 8 shots along the aim for now), `Match` builds the duel from the capture's pieces and sends the real `WeaponView`s; #7 tests updated to the pistol at 40 m with chest aim (13 hits, no magazine limit yet): U1–U3, U7, U9.
3b. **Spread**: seeded cone, fixed shotgun pattern: U4, U8, U8b, U8c.
3c. **Magazine and reload** (pure, `aim(role, frame, reload)`, D14 order; `Match` passes `false` until slice 4); #7 tests that fire more than 8 times adjusted for the reload: U5, U6, U10, U10b.
4. **Match wiring**: `reload` edge through `apply_inputs`, weapon views in the duel phase, `DuelistView` and shots in snapshots: G1–G5.
5. **Client weapon model and HUD**: `weapon.ts`, `latch.ts` + R key, HUD text: T0, T1, T2.
6. **Client effects**: muzzle flash, tracers, hit marker (C1).
7. **Docs**: design doc tier table, architecture, CLAUDE.md.
