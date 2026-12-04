# Game design

Status: rules decided (2026-11-14, #1). Numbers marked _tuning_ are starting values to adjust in playtests, not design decisions.

## Pitch

A normal 3D chess game between two players, except captures are not automatic:
when a piece tries to take another, both players drop into a first-person **duel** and fight it out with guns.
The more valuable the piece, the better its gun, and each piece moves in the duel the way it moves on the board.

## Core loop

```
            ┌──────────────────────────────────────────┐
            ▼                                          │
   Chess phase (turn-based, chess clock running)       │
   player to move picks a legal move                   │
            │                                          │
     ┌──────┴────────┐                                 │
  quiet move      capture move                         │
     │               │                                 │
     │               ▼                                 │
     │        Duel phase (real-time FPS, 1v1)          │
     │        clocks paused; gun + trait by piece      │
     │               │                                 │
     │        winner decides the square                │
     │               │                                 │
     └───────┬───────┘                                 │
             ▼                                         │
   apply result, check game end ──── game goes on ─────┘
             │
          game over
```

## Chess phase

- Standard chess rules: legal moves, check, checkmate, stalemate, castling, en passant, promotion,
  with one addition: [king capture](#king-capture).
- Draws are automatic (no claims): stalemate, threefold repetition, the 50-move rule (100 half-moves without
  a capture, pawn move or duel), and insufficient material **only** when just the two kings remain. Positions
  like king and bishop against king are not drawn, because a duel can still decide them.
- Server validates every move; clients only propose moves.
- Played on the 3D board (`chess-set.glb`). Camera is a free/orbit view over the board, not first person.
- **Chess clock**: each side starts with the match's **Time control** minutes, picked before Play from the
  presets 1+0, 2+1 (Bullet), 3+0, 3+2, 5+0 (Blitz), 10+0 (default), 15+10 (Rapid); players are paired only with
  someone who picked the same one. The **Increment** is added to the mover's clock when a move is accepted (a
  capture gets it when its duel starts; a move that ends the game gets none). The clock runs only in the chess
  phase and is paused during duels. Running out of time loses the game (standard chess flag rules).
- Offering a draw works as in normal chess, during the chess phase. Resigning is allowed at any time,
  including during a duel.
- The **Move list** (#74) beside the board shows every move so far in short algebraic notation, numbered in pairs
  (`1. e4 e5`), in the player's language's piece letters. Each capture carries its **Duel mark**: won `exd5 ⚔`, or
  lost, struck through with ✗ (a failed capture still uses its turn). Check `+` and mate `#` follow the position after
  the move: a failed capture that leaves the attacker's king exposed gets `+`, and taking that king is written `Qxe1#`.
  The score (`1-0`, `0-1`, `½-½`) ends the list once the match is over. It can be collapsed and is hidden during duels.

## Capture → duel

**Every capture is a duel.** No capture is certain, even queen takes pawn.
The only exception is [king capture](#king-capture).

- **Attacker**: the player whose piece made the capturing move, playing as that piece.
- **Defender**: the owner of the piece being taken, playing as that piece.
- En passant is a capture: the defender is the pawn being taken.
- A pawn promoted on an earlier move duels as the piece it promoted to. A pawn making a promoting capture
  duels as a pawn, and promotes only if it wins.
- Both players move into the [arena](#arena) in first person, with the [weapon](#weapon-tiers) and
  [trait](#movement-traits) of the piece they are playing.
- Both start with **full, equal health** in every duel. Health does not carry over between duels.
- **Duel countdown: 3 s.** Every duel opens with a countdown (3, 2, 1, Fight!). Both duelists stand at
  their spawns and can only aim: no moving, jumping, traits, shooting or reloading. The time limit starts
  when it ends. A duelist who drops during it pauses the duel as usual, and the countdown restarts in full
  when it resumes; a drop later in the duel resumes the fight at once.

### Duel end

- A duelist reaching 0 health loses.
- **Time limit: 60 s**, after the countdown. On timeout the duelist with more health remaining wins; an exact tie goes to the defender.
- No respawns inside a duel.

### Outcomes

| Result | Board effect |
| --- | --- |
| Attacker wins | Capture happens as in normal chess: defender's piece removed, attacker's piece takes the square. |
| Defender wins | Capture fails: **attacking piece is removed**, defending piece stays on its square. |

Either way the turn then passes to the other side, as after any chess move.

If the attacking piece was the **king** and it loses, the king is removed and **its side loses the game**.

### King capture

Losing a duel can leave the attacker's side in a position normal chess forbids: still in check
(they captured to escape check and lost), or with their king newly exposed (the piece that died was pinned).

- In that case the post-duel board is accepted as-is, and the other side moves next.
- If the king of the side that just lost the duel is attacked (an **exposed king**), the side to move's
  only legal moves are the captures of that king.
- **Capturing a king wins the game immediately, with no duel.**

This is the only time a king can be captured. In normal play a king is never left in check, so checkmate
still ends most games.

## Weapon tiers

Better piece = better gun, tied to standard chess value. Weapon categories are generic; exact stats are _tuning_.

| Piece | Value | Tier | Weapon |
| --- | --- | --- | --- |
| Pawn | 1 | 1 | Pistol |
| Knight | 3 | 2 | Shotgun (strong close range) |
| Bishop | 3 | 2 | SMG |
| Rook | 5 | 3 | Assault rifle |
| Queen | 9 | 4 | Heavy weapon (e.g. LMG or high-damage rifle) |
| King | — | 3 | Assault rifle: strong but not the best, so the king does not dominate attacks |

Design intent: a pawn taking a queen should be possible but hard; a queen taking a pawn should be likely but not guaranteed.

Starting stats (#8, all _tuning_; the table lives in `shared/src/weapons.rs`). Durations are in real time (the server converts them to 60 Hz ticks); spread is the
cone half-angle; damage falls linearly from 100% at `near` to `min` at `far` metres. Every weapon is automatic
(hold to fire); R reloads, and an empty magazine reloads by itself. Health is 100 for every piece.

| Weapon | Damage per shot | Shots per pull | Interval | Spread | Falloff | Magazine | Reload |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Pistol (pawn) | 15 | 1 | 0.4 s (2.5/s) | 0.25° | 15→40 m, 50% | 8 | 1.5 s |
| Shotgun (knight) | 8 | 8 pellets | 0.9 s | 6° (fixed ring) | 6→20 m, 20% | 5 | 2.5 s |
| SMG (bishop) | 9 | 1 | 0.1 s (10/s) | 1.8° | 12→35 m, 50% | 30 | 2 s |
| Assault rifle (rook, king) | 14 | 1 | 0.133 s (7.5/s) | 0.9° | 25→60 m, 60% | 25 | 2.2 s |
| LMG (queen) | 18 | 1 | 0.133 s (7.5/s) | 1.2° | 30→70 m, 70% | 60 | 3.5 s |

## Movement

Every duelist moves the same way (#19); numbers are _tuning_ (`shared/src/movement.rs`):

- Momentum: top speed 8 m/s, reached in about 0.13 s (acceleration 60 m/s²); with no input a duelist slides to a
  stop in about 0.16 s (friction 50 m/s²). Changing direction takes a moment.
- Jump (Space): about 0.95 m high, about 0.6 s in the air (jump speed 6.5 m/s, gravity 20 m/s²); only from the
  ground, one jump per press. Air control is reduced (15 m/s²) and there is no friction in the air.
- The hitbox moves with the body: a jumping duelist can dodge a shot aimed at its chest.
- The hitbox is the piece's shape (`shared/hitboxes.json`, stacked elliptical cylinders measured per 0.1 m from the
  chess set, #52): a shot hits what the shooter sees, so thin pieces (bishop, queen, king) are harder to hit than wide
  ones (rook, a pawn's base). It turns with the duelist: a knight is about 0.6 m wide side-on but under 0.3 m
  front-on. It also hops, leans and squashes with the body animation (#56): the server works out each duelist's pose
  every tick, the hitbox takes it, and the client draws the same pose. Lag compensation rewinds the facing and the
  pose with the position. Spreads were tightened by about 0.6× with the first piece-shaped hitbox, keeping average
  hit rates near the old uniform body's.
- No sprint, crouch or dodge in the base movement: those belong to the piece [traits](#movement-traits) (built, #14).

## Movement traits

Each piece has one movement ability in duels that echoes how it moves on the board.
Health and base movement speed are the same for every piece; only the gun and the trait differ.
Cooldowns, distances and speeds are _tuning_.

Built (#14): the trait key (Left Shift by default, rebindable in Settings, #66); it runs in the shared movement step, so the server enforces cooldowns and
the client predicts it. Numbers are _tuning_ (`shared/src/movement.rs`, plan [traits](plans/traits.md)).

| Piece | Trait | Numbers |
| --- | --- | --- |
| Pawn | **Forward charge**: short burst of speed along the facing, forward only | 14 m/s for 0.5 s, 5 s cooldown |
| Knight | **Double jump**: second jump in mid-air (Space), hops onto low cover | jump speed again, back on landing |
| Bishop | **Diagonal dash**: quick dash along the facing-relative diagonal nearest your movement keys (none: forward-left) | 20 m/s for 0.2 s (4 m), 3 s cooldown |
| Rook | **Sprint**: while the trait key and forward are held, very fast; the run turns slowly (camera free) | 13 m/s, turns 90°/s, no cooldown |
| Queen | **Dash**: quick dash along your movement keys, any direction (none: forward) | 20 m/s for 0.2 s (4 m), 3 s cooldown |
| King | **Blink**: short teleport along your movement keys (none: forward), stops before cover | 4 m (one square), 10 s cooldown |

Dashes and charges slide along walls and end when fully blocked; momentum after them fades normally.

## Balance tuning

The _tuning_ numbers above (weapons, traits) are adjusted from recorded duels (#67, plan
[balance-report](plans/balance-report.md)) with the **balance report**: [`docs/balance/duel-report.sql`](balance/duel-report.sql),
read-only, run with `psql` against the database (locally:
`docker compose exec -T postgres psql -U fps_chess -d fps_chess -f - < docs/balance/duel-report.sql`; in production
the same inside the stack's Postgres container). Its sections: win rate per piece pair (whoever attacked), per piece
(attacking and defending), accuracy per weapon, fight time, timeout rate, and the win rate at White's spawn per arena.

- **Counted duels**: eliminated or timed out; abandoned duels say nothing about the guns and are left out.
- **Tiers**: pawn 1, knight 2, bishop 2, rook 3, king 3, queen 4 (the weapon table). The better piece of a pair should
  win, whoever attacks, by its **tier gap**: 0 → 45–55%, 1 → 55–65%, 2 → 65–75%, 3 (pawn vs queen) → 75–85%. A
  piece against itself reads as attacker bias; rook vs king (one weapon) tests only the traits.
- **Timeout rate** under 10% of counted duels (at or over: damage too low, or the arenas too safe).
- **Minimum sample**: no tuning pass before 300 counted duels; a weapon changes only on pairs with at least 30 counted
  duels each (the report marks the rest `low sample`).
- **Procedure**: run the report; take the pairs `out of band`; change one weapon at a time, in `shared/src/weapons.rs`
  (and this page's weapon table); traits are not recorded, so a trait is judged only by its piece's win rate once its
  weapon's pairs are in band, and changed in `shared/src/movement.rs` one at a time. Mind the skill confound: only
  matches with an account are recorded, friends play private matches, and the duelists' ratings differ. Record each
  change and its reason in the log below.

Change log: none yet (4 duels on record when the report was built, 2026-11-29).

## Arena

- **An arena pool** (#27, plan [arena-pool](plans/arena-pool.md); maps since plan [map-pool](plans/map-pool.md)):
  each duel is fought in one of the pooled arenas — **Crucible**, **Crossroads**, **Monolith** and **Split** —
  drawn at random, never the previous duel's arena of the same match. Choosing by square or matchup stays
  possible later.
- **Spawns per arena** (plan [map-pool](plans/map-pool.md) D5): each arena lists its two spawns, White's and
  Black's, point mirrors of each other and at least 8 m apart; each duelist starts at its side's spawn facing the
  other. In the new maps the spawns need not see each other (the duel countdown allows only aiming anyway).
- **The four pooled maps** (plan [map-pool](plans/map-pool.md), from the project owner's top-down drawings): each a
  36 × 36 m room (the drawing scaled 2×) built from the modular kit (brick-wall perimeter, gothic corner pillars, chess-tile floor),
  point-symmetric, with invisible 30 m bounds; the drawings' raised levels are the kit's 0.9 m platforms, their
  sunken pit and trench are flat floor, and their power-up spots are open floor (no pickups).
  - **Crucible**: corner spawns (NW / SE); a corridor along each spawn's side wall, a raised catwalk (three
    platforms) along each flank wall with a ramp at each end, containers, crates and a pillar around an open centre.
  - **Crossroads**: north / south spawns behind a divider wall with three doors; three lanes split by walls;
    crates and a container per side; an open band across the middle.
  - **Monolith**: west / east spawns in alcoves with short stub walls and gates; a central 0.9 m platform with
    a rook statue and two pillars on it and a ramp on each side; rook-statue bastions, four ring pillars,
    crates.
  - **Split**: diagonal corner spawns (SW / NE), each behind a wall with a door; an L-shaped raised deck per
    side (a grid of platforms, one ramp, crates on top); a walled core in the middle open to west and east.
  Layouts: `client/assets-src/arenas/<name>.layout.json` → `shared/arenas/<name>.json`.
- **Placeholder arena** (built, #9): a 40 × 56 m room enclosed by 4 m walls, with point-symmetric cover —
  two full-height pillars, two mid walls (tall cover) and four low covers (chest height, too high to jump
  onto). Spawns face each other 40 m apart across a clear centre line. The layout is _tuning_ and lives in
  code (`placeholder()` in `shared/src/arena.rs`); the floor is the plane y = 0. Cover stops both movement
  and shots. Kept for tests; duels no longer use it.
- **Crypt** (mid-range; retired from the pool, kept with its tests): a 40 × 56 m room built from the project's modular kit — brick walls
  (2.9 m) on the long sides, iron fences with a gothic gate on the short sides, gothic pillars in the corners,
  a chess-tile floor. Inside, kept simple and point-symmetric (plan [crypt-layout](plans/crypt-layout.md),
  24 pieces): three lanes — a centre lane and two flanks — split by fence walls in each half, open in the
  centre and at the spawn ends; a small court of two rook statues flanking the spawn-to-spawn line and two
  pillars; a low cover in the centre lane on each side; in the flanks two raised platforms (0.9 m), one per
  side with a stone ramp facing its own spawn, a high cover near each spawn and a pawn statue mid-flank; a
  clear run along each long wall for the rook's sprint; spectral braziers by the spawns. Spawns at (0, ±20) and the clear centre line. Every placed piece is one
  collision box from its bounds and stops movement and shots (a ramp is a sloped wedge instead: walked up
  and down without jumping, a wall at its high end and its high sides, it stops shots at its slope — plan
  [ramps](plans/ramps.md)); invisible 30 m bounds keep a knight from
  double-jumping out over the walls. The layout is data (`client/assets-src/arenas/crypt.layout.json`); its
  boxes are generated into `shared/arenas/crypt.json` (plan [crypt-arena](plans/crypt-arena.md)).
- **Courtyard** (long-range; retired from the pool, kept with its tests): the crypt's room and perimeter with an open interior (16 pieces): two raised
  platforms (0.9 m) on the centre flanks, each with a ramp from its own side; sparse tall gothic pillars; two
  rook statues beside the clear centre line; two low covers; braziers by the spawns. Two 48 m lanes along
  x = ±9 stay clear at eye height — rifle, LMG and pistol country. Data in
  `client/assets-src/arenas/courtyard.layout.json` → `shared/arenas/courtyard.json`.

## Shot effects

Cosmetic, client-only (#51, plan [bullet-effects](plans/bullet-effects.md)): every shot's **tracer** flies from the
gun at 200 m/s, its size and tint telling the guns apart (a shotgun shows all its pellets, the own included); where
it ends, when the tracer gets there, the arena shows sparks with stone chips and smoke (walls and cover) or a dirt
kick (the floor) and keeps a **shot mark** for 6 s; a hit on the opponent shows a **hit burst** in their colour and
flashes their body white. The own gun throws a brass **casing** per trigger pull.

## Audio

Every event makes a **sound cue** (#50, plan [game-audio](plans/game-audio.md)), synthesised in the browser (Web
Audio; no recorded samples, no music):

- **Duel**: a gunshot per weapon (five), reload, hit marker, damage taken, footsteps (every 2.2 m on the ground),
  jump, landing, one sound per movement trait, the countdown's ticks and "fight", duel won / lost.
- **Chess**: a move, a capture (as its duel opens), check, the own clock entering low time, match won / lost / drawn.
- **Menu**: a click on every button, a chime when a match is found (not on a rejoin).
- The opponent's gunshots and footsteps come from where they are (3D, heard from the first-person camera, nothing
  beyond 30 m); everything else is centred. The Settings volume scales all of it (squared curve; 0 mutes). Audio
  starts on the first click or key press (browser autoplay rules).

## Match structure

- A match is exactly two players: white and black.
- Matchmaking pairs two players and creates the match.
- A player in the queue can leave any time before being paired (the menu's Cancel,
  `leave_queue`); re-queueing is a fresh wait.

### Rematch

> Built (#61). Plan: `docs/plans/rematch.md`.

- When a match ends with both players still connected (neither away), the **Game over screen** offers a
  **Rematch** for 30 seconds from game over; offering does not extend that window. Guests and accounts alike.
- Either player may offer; one offer is open at a time, and only the opponent can accept or decline it.
- Accepting starts a new match between the two at once, without the queue: the same time control, sides
  swapped, a fresh board, clocks and duel tally, and a new rejoin token. It is rated and recorded like any
  match, and when it ends the pair can rematch again.
- Declining, either player leaving the game over screen (Main menu or Play again; leaving withdraws an own
  offer) or disconnecting, or the window running out ends rematch for both. There is no rejoin into a finished
  match. If an accept and a leave cross, the one the server receives first wins.

### Practice range

> Built (#73). Plan: `docs/plans/practice-range.md`, ADR-0014.

- A **Practice** page in the Header (guests and accounts): pick a piece (its weapon and trait) and an arena of
  the pool, or Random, and start. You play alone against a **Target dummy**, a pawn that never shoots, standing
  still or strafing (key M). There is no countdown and no time limit, and you cannot be hurt.
- The dummy has duel health; brought down, it shows the time to kill and comes back 2 s later at full health.
  A panel shows shots, hits, accuracy, the last and the best time to kill. Leave practice returns to the page.
- The server runs it like a duel (hits are exactly a duel's). It is never rated or recorded, and a dropped
  connection ends it (no rejoin).

### Private match

> Built (#64). Plan: `docs/plans/private-match.md`.

- From the **Ready card**, **Create private match** (with the chosen time control) opens an **Invite**: the
  card shows its 8-character **Invite code**, the link `/?join=<code>` and Copy link while the host waits.
- A friend who opens the link (guest or account) sees the card in join mode and clicks Join match: the two
  are paired at once, without the queue, colours by coin flip, with the host's time control. The match is
  like any other: rated and recorded when accounts play, with a rematch after it. Before joining, the card shows
  the **Invite preview**: who invited them and the time control (#84); a link whose invite is gone shows the
  normal card with the "expired or already used" note at once.
- An invite is used once. It closes when the host cancels or disconnects, or 10 minutes after it was
  created ("Invite expired"). A used, expired, cancelled or unknown code all read "This invite has expired or
  was already used"; an account cannot join its own invite.

### Playing a bot

> Built (#89). Plan: `docs/plans/bot.md`, ADR-0015.

- From the **Ready card**, **Play vs bot** (Easy, Normal or Hard, with the chosen time control) starts a match
  at once against a **Bot**, guests and accounts alike, colours by coin flip. The opponent shows as
  "Bot (Normal)". Bot matches are never rated or recorded.
- The bot plays both phases by the same rules and inputs as a player and sees only what a player sees: the
  enemy only along a clear line of sight, or where it heard them shoot. It thinks on its own clock and waits at
  least 0.4–0.9 s before a move.
- **Difficulty** sets chess and duels together. Easy searches one move ahead with a lot of noise, reacts in
  450 ms and aims loosely; Normal searches 3 plies, reacts in 300 ms, flanks and reloads in cover; Hard searches
  5 plies, weighs each capture by its **Duel odds** (the weapon tier gap, then the duels already fought in the
  match), reacts in 180 ms, aims tightly and uses its trait tactically.
- It declines draw offers, never resigns, and accepts a rematch. Play again starts a new bot match at the same
  level.

### Disconnects

> Built (#7, #15): the duel grace period, the 60 s away budget, and rejoin by a per-match token in any
> phase (ADR-0006). Plan: `docs/plans/reconnect.md`.

- **During a duel**: the duel pauses (time limit included) for a **15 s grace period**. If the player
  reconnects, the duel resumes; if not, they lose the duel. The 15 s is a budget per duelist per duel:
  time away is used up across all their disconnects in that duel. If both duelists are away when the first
  grace runs out, that duelist loses the duel and the match goes on.
- **Any disconnect** longer than **60 s** in total forfeits the game (the **away budget**: one per player per
  match, used up across every disconnect, chess phase and duels alike). If the opponent is away too when
  it runs out, the match ends with no result.
- During the chess phase the disconnected player's clock keeps running.

## Deferred

Decided to leave for later; not blocking current work.

- More arenas and other ways to choose one (by square, by matchup) (see [Arena](#arena)).
- Time-control options other than 10 min (e.g. blitz, increment), chosen per match.
- Spectating, ranked rating.
- Exact weapon stats, trait cooldowns and distances (playtest tuning; first values in place; the targets and
  procedure are in [Balance tuning](#balance-tuning)).

## Implications for the code

Built (#3–#9): queue-paired two-player matches; the server rules engine; the match as a state machine
(chess phase → duel on a capture → chess phase … → over) with chess clocks, resign and draw offers; real
duels on the fixed-tick FPS loop with health, a 60 s time limit, the grace period and rejoin. Every piece
uses its tier's weapon (#8): server-side hitscan with spread, falloff, magazines and reloads. Duels run in
the arena (#9): the server and the client's prediction collide with its walls and cover, and hitscan and
tracers stop at them. Each piece has its movement trait (#14) in the shared movement step.

Still to build:
- **Duel view** polish (#10), **lag compensation** (#11).

See [ADR-0004](adr/0004-captures-resolved-by-fps-duel.md).
