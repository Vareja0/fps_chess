# Glossary

Terms used in code, issues and docs. Use these words; avoid the listed synonyms.
Game rules: [docs/game-design.md](docs/game-design.md).

## Game

- **Match**: one game between two players (white and black), from first move to game over. _Avoid:_ room, game (ambiguous), lobby.
- **Queue**: players waiting to be paired into a match, first come first served; one queue per **Time control**. _Avoid:_ lobby, waiting room.
- **Private match**: a match between a player and the friend they invited, paired directly without the **Queue**; otherwise a match like any other (rated and recorded when **Accounts** play, **Rematch** after it). _Avoid:_ custom game, friendly, lobby.
- **Invite**: the open offer of a **Private match**: its **Invite code** and **Time control**, held by its creator (the host) until a friend uses it, the host cancels or leaves, or 10 minutes pass; usable once. _Avoid:_ challenge, room.
- **Invite code**: the 8-character, case-insensitive code naming an **Invite**; carried in the invite link (`/?join=<code>`). _Avoid:_ room code, game id, token (a token is a secret of its own kind).
- **Invite preview**: what a friend sees about an **Invite** before joining it: the host's **Display name** and the **Time control**; only while the invite is open. _Avoid:_ invite details, lobby info.
 the other player in a player's match.
- **Side**: white or black; the player controlling those pieces. _Avoid:_ team.
- **Chess phase**: turn-based part of a match where the side to move picks a move on the board.
- **Move**: a chess move proposed by a player and validated by the server.
- **Phase**: the stage a match is in: chess phase, duel, or over (the match has ended).
- **Draw offer**: a player's proposal to end the game as a draw; open until the opponent accepts, declines or makes a move.
- **Capture**: a move that would take an enemy piece. Does not resolve immediately; starts a duel.
- **Captured pieces**: the pieces one player has taken from the opponent; shown on that player's **Player card**. _Avoid:_ taken pieces, material diff.
- **Duel**: real-time 1v1 first-person fight that decides a capture. _Avoid:_ fight, battle, round.
- **Attacker**: in a duel, the player whose piece made the capturing move, and that piece.
- **Defender**: in a duel, the owner of the piece being captured, and that piece.
- **Duelist**: either player in a duel (the attacker or the defender). _Avoid:_ fighter, combatant.
- **Health**: a duelist's hit points; full and equal for both at the start of every duel, never carried over. _Avoid:_ HP, life.
- **Duel countdown**: the 3 s that open every duel, when both duelists can only aim (no moving, traits, shooting or reloading); the **Time limit** starts when it ends. Restarts in full if a duelist drops during it. _Avoid:_ warmup, freeze time, prep.
- **Duel intro**: the short move from the board into a duel's **Arena** when it starts: the board view closes in on the capture's square while the captured piece tips over, then the arena fades in; it plays inside the **Duel countdown**. _Avoid:_ cutscene, transition.
- **Duel outro**: the short move from the arena back to the board when a duel ends, during which the **Elimination** plays; the board takes input from its first moment. _Avoid:_ cutscene, transition.
- **Elimination**: how the losing duelist goes down at the end of a duel: the opponent's piece topples, or your own view falls. Only shown; it changes nothing. _Avoid:_ death, kill animation.
- **Tier gap**: how many weapon tiers apart a duel's two pieces are (pawn 1; knight and bishop 2; rook and king 3; queen 4), 0 to 3; the better piece is the higher tier's. _Avoid:_ value difference, rank gap.
- **Balance report**: the read-out of recorded duels used to tune weapons and traits: win rates per piece pairing, per piece and per arena side, accuracy per weapon, fight times and the timeout rate. Only for tuning; players never see it. _Avoid:_ stats, analytics, telemetry.
- **Time limit**: the 60 s a duel is fought at most, counted from the end of the **Duel countdown**; on expiry more health wins, an exact tie goes to the defender. Paused while a duelist is away.
- **Result**: how a match's chess game ended: the winning side (or a draw) and the reason. _Avoid:_ outcome (used for a single duel).
- **Failed capture**: a capture whose attacker lost the duel; the attacking piece is removed and the defender stays.
- **Exposed king**: a king left attacked by the side to move after its own side's failed capture; it can be taken (king capture).
- **Move list**: the moves played so far in a match, in short algebraic notation and numbered in pairs, each capture with its **Duel mark**, ending in the score once the match has a **Result**. _Avoid:_ move history (the History screen is past matches), PGN, score sheet.
- **Duel mark**: what a capture in the **Move list** shows about its duel: won (the capture stands) or lost (a **Failed capture**: the move is struck through). _Avoid:_ duel result, outcome badge.
- **Arena**: the map a duel is played in.
- **Arena pool**: the arenas a duel may be fought in; each duel draws one at random, never the previous duel's arena of the same match.
- **Spawn**: where a duelist stands when a duel starts; each **Arena** has two, one per side, facing each other. _Avoid:_ start point, respawn (a duel has no respawns).
- **Cover**: arena geometry (walls, pillars, low blocks) that stops movement and shots. _Avoid:_ obstacle, prop.
- **Ramp**: arena geometry with a sloped top that duelists walk up and down without jumping; like cover, it stops movement from its sides and stops shots. _Avoid:_ slope, incline.
- **Arena model**: what an arena looks like; drawn to fit its cover exactly (a ramp's drawn top may differ from its slope by up to 0.1 m), it never decides movement or shots. _Avoid:_ map mesh, level geometry.
- **Practice range**: a solo session to try a piece's **Weapon** and **Trait** in an **Arena** against a **Target dummy**; no chess, no countdown, no **Time limit**, never rated or recorded. _Avoid:_ training mode, sandbox, tutorial.
- **Target dummy**: the **Practice range**'s target: a pawn-shaped body with duel **Health** that never shoots, standing still or strafing; it respawns 2 s after it is brought down. _Avoid:_ bot, enemy, NPC.
- **Bot**: a server-run opponent that takes a match's seat and plays both phases through the same commands and inputs as a player, seeing only what a player would; bot matches are never rated or recorded. _Avoid:_ AI, CPU, NPC, engine (the engine is only its chess part).
- **Difficulty**: a **Bot**'s level, Easy, Normal or Hard, setting its chess strength and its duel skill together. _Avoid:_ level, skill.
- **Duel odds**: a **Bot**'s estimate of the chance that a capture's attacker wins the duel, from the **Weapon tier** gap and, at Hard, the duels already fought in the match. _Avoid:_ win rate (that is measured, not estimated).
- **Weapon tier**: gun strength (1-4) given by the piece a player duels as; follows piece value.
- **Weapon**: the gun a duelist uses, given by the piece it plays (see weapon tier); every piece of a kind has the same one. _Avoid:_ gun (in code), loadout.
- **Magazine**: the shots a weapon can fire before it must reload; full at the start of every duel. _Avoid:_ clip.
- **Reload**: refilling the magazine; takes the weapon's reload time, no firing meanwhile, cannot be cancelled.
- **Reload animation**: the first-person weapon's dip and tilt while a reload runs, lasting the reload time; the enemy's weapon has none. _Avoid:_ reload anim.
- **Pull**: one trigger pull by a duelist: uses one round of the magazine and releases one shot (several for the shotgun). Decided per input frame. _Avoid:_ shot (a pull may release several).
- **Shot**: one bullet or shotgun pellet fired, decided by the server. _Avoid:_ bullet (a shotgun fires several shots at once).
- **Hit**: a shot that struck the opponent and dealt damage.
- **Hitbox**: the shape a shot must enter to hit a duelist; it follows the duelist's piece (thin bishop, wide rook, a knight longer front to back than side to side) and turns with the duelist's facing and takes its **Body pose** (hop, lean, squash), unlike the uniform body used for movement. _Avoid:_ hurtbox, collider.
- **Trait**: the one movement ability a piece has in duels (e.g. knight double jump). _Avoid:_ skill, power.
- **Cooldown**: the wait after using a trait before it can be used again. _Avoid:_ recharge.
- **King capture**: taking an exposed king; wins the game instantly, no duel.
- **Chess clock**: per-side thinking time, starting at the **Time control**'s minutes; runs in the chess phase, paused during duels.
- **Time control**: a match's clock rule, written `minutes+increment` (e.g. `3+2`); one of the presets 1+0, 2+1, 3+0, 3+2, 5+0, 10+0 (the default), 15+10. Both players of a match picked the same one. _Avoid:_ time format, game speed, time mode.
- **Increment**: seconds added to the mover's **Chess clock** each time one of their moves is accepted, except a move that ends the game. A capture gets it before its duel.
- **Bullet / Blitz / Rapid**: the **Time control** categories: Bullet 1+0 and 2+1; Blitz 3+0, 3+2 and 5+0; Rapid 10+0 and 15+10.
- **Grace period**: time a duel waits, paused, for a disconnected duelist to return before they lose it. 15 s per duelist per duel, used up across all their disconnects in that duel.
- **Away**: a player whose connection is gone during a match; their seat is kept until they rejoin or their **Away budget** runs out. In the chess phase their clock keeps running; in a duel the duel is paused until they rejoin or their grace period runs out.
- **Away budget**: the 60 s a player may be away in total during one match, across every disconnect in both phases; when it runs out they forfeit. _Avoid:_ disconnect timer, timeout (that is running out of clock).
- **Rejoin**: a disconnected player's new connection taking back their seat in the match, in any phase, until the match ends. _Avoid:_ reconnect (the client's act of opening a new socket).
- **Display name**: the name shown to the opponent: an **Account**'s **Username**, or a **Guest**'s chosen menu name (sanitized by the server; not unique). _Avoid:_ nickname.
- **Piece value**: standard chess value (pawn 1, knight/bishop 3, rook 5, queen 9) used to pick the weapon tier.
- **Piece**: a chess piece on the board. Has a color and a kind.
- **Forfeit**: losing because you left the match: your **Away budget** ran out, or your connection stalled (opponent wins, reason "opponent left").
- **No result**: a match that ended with no winner and no draw: nothing is recorded and no rating changes (both players away at once, or a **Server restart** that ran out of **Restart grace**). _Avoid:_ abort (in prose), void, cancelled.
- **Server restart**: the time from the server being told to stop until it exits (a deploy): nobody new is paired, bot matches and practice end at once, and running matches may still finish within the **Restart grace**. _Avoid:_ maintenance, downtime, shutdown (in player-facing text).
- **Restart grace**: how long running matches may still play during a **Server restart** (5 minutes by default); a match still running when it runs out ends with **No result**. _Avoid:_ grace period (that is a duel's rejoin grace).
- **Board**: the 8x8 chess position (`shared::chess::Board`), and its 3D model.
- **Square**: one board cell, `file` 0..8 (a..h) and `rank` 0..8 (1..8). `SQUARE_SIZE` world units wide.

## Accounts

- **Account**: a registered player identified by a unique **Username** and a password; keeps **Progress** across matches. _Avoid:_ user, profile (the **Profile page** is a screen about an Account, not another name for it).
- **Guest**: a player without an **Account**; chooses a **Display name** each visit; no progress is saved.
- **Username**: an **Account**'s unique name (3–20 characters of `A–Z a–z 0–9 _ -`, unique case-insensitively); also that **Account**'s **Display name**. _Avoid:_ login, handle.
- **Session token**: the opaque secret a client sends in `join` to play as an **Account**; created by signup or login, stored in Redis, expires after 30 days without use. Despite the name, unrelated to a **Session** (one WebSocket connection) and to the per-match rejoin **token**. _Avoid:_ JWT, API key.
- **Attempt limit**: how many login or signup attempts a client may make in a fixed window (per **Username** and per client IP); past it the server refuses with "too many attempts" until the window ends, even a correct password. _Avoid:_ rate limit (in prose), lockout, ban.
- **Log out everywhere**: revoking every **Session token** of an **Account** at once, the one in use included. _Avoid:_ sign out all, revoke sessions.
- **Account deletion**: an **Account** removing itself for good: its **Progress** and **Session token**s go; its past matches stay in opponents' **Match history** under the name it had, as a guest's would. _Avoid:_ deactivation, closing the account.
- **Progress**: an **Account**'s persistent record: matches played, won and drawn, and its **Rating**.
- **Record**: an **Account**'s wins, losses and draws, from its **Progress** (losses = played − won − drawn). _Avoid:_ score, stats.
- **Win rate**: wins as a whole percentage of matches played; none while nothing has been played.
- **Leaderboard**: the ranking of **Account**s by **Rating**, provisional ones left out. _Avoid:_ ladder, high scores.
- **Rank**: an **Account**'s place on the **Leaderboard**; equal ratings share a rank (1, 2, 2, 4). _Avoid:_ position, place.
- **Rating**: a number tracking an **Account**'s strength, updated after every match; new accounts start at 1200, and a **Guest** counts as rating 1200 whose strength is unknown. How much one match moves it depends on how sure the rating is (its **Rating deviation**). _Avoid:_ Elo (the old placeholder; ADR-0012 uses Glicko-2), MMR.
- **Rating deviation**: how unsure an **Account**'s **Rating** is: high for new and long-inactive accounts (their rating moves a lot per match), shrinking as they play. _Avoid:_ RD (in prose), uncertainty, confidence.
- **Provisional rating**: a **Rating** whose **Rating deviation** is still high (above 110): shown with a "?" after it. _Avoid:_ unranked, placement.
- **Match history**: an **Account**'s record of its finished matches, newest first: when, the opponent's **Display name** (or that they were a **Guest**), the **Result** from the account's side, and its **Rating** before and after. Matches between two **Guests**, and matches that end with no **Result**, are not in anyone's history. _Avoid:_ game log, match log, replay (a replay would re-show the play itself).
- **Duel record**: what **Match history** keeps about one decided duel of a match: its place in the match, the capture move, the arena, both pieces, which duelist won and why, both final **Health**s, how long it was fought, and each duelist's **Shot**s and **Hit**s. A duel cut short by the match ending has no record. _Avoid:_ duel log, replay.
- **Accuracy**: one duelist's **Hit**s divided by its **Shot**s in one duel (a shotgun pull counts every pellet). _Avoid:_ hit rate.

## Client

- **Board view**: the client's chess-phase view: orbit camera over the board, click to select and move pieces.
- **First-person view**: the client's duel view: you are the piece, WASD + mouse. It starts fresh with each duel and ends with it: nothing (position, camera feel, arena, weapon, trait) carries over to the next duel.
- **Duel HUD**: the on-screen information during a duel: matchup, time left, both healths, weapon and ammo, and the **Duel countdown** while it runs.
- **Matchup banner**: the duel HUD banner naming the duel's pieces, e.g. ♝ vs ♟. _Avoid:_ versus screen, fight card.
- **Player card**: the board-view panel for one player: **Display name**, side, **Captured pieces** and the **Chess clock**; highlights the side to move and carries the check badge. _Avoid:_ player panel, status card.
- **Menu**: the screens around a match, under the **Header**: the Play page (the **Board preview** and the **Ready card**), How to play, Settings, and for a logged-in **Account** the **Player hub** pages; plus searching, the match-found splash and rejoining. _Avoid:_ lobby, frontend, launcher.
- **Client stage**: what the client is doing right now: **Menu** (a hub page or the guest menu), Queued (join sent or waiting for the socket), Splash, In match, Rejoining, or **Game over screen**; always exactly one. _Avoid:_ session (that is the server's WebSocket connection), app state, lifecycle.
- **Player hub**: the **Menu** as a logged-in **Account** sees it: the Play page with **Home** under it, the **Profile page** and the **History screen** in the **Header**. **Guests** see the Play page with the how-it-works steps and a login card instead. _Avoid:_ dashboard, lobby.
- **Header**: the bar across the top of every **Menu** page, for guests and accounts: the wordmark, Play, How to play, Settings (and Profile, History for an **Account**), and who is playing (a guest with Log in, or the account's **Username**, **Rating** and Log out). _Avoid:_ hub bar, navbar, sidebar.
- **Ready card**: the Play page's panel for starting a match: the **Display name** (or the account's **Username**), the **Time control** chips and Enter arena; while queued it shows the search (time searching, Cancel); while hosting an **Invite** it shows the code, the link and Cancel; opened from an invite link it is in join mode (Join match, Dismiss). _Avoid:_ play panel, lobby card.
- **Board preview**: the Play page's static picture of the chess board with every piece, turnable 180°; decoration, not the live board. _Avoid:_ arena preview (an **Arena** is a duel map).
- **Board theme**: the colour set picked in Settings from a few presets: the board's squares and frame, both sides' pieces (on the board, as duel bodies and in the **Board preview**), the UI colours (the menu's and in-game UI's surfaces, text, buttons and selection), and the 3D world (background, sky, haze, lights, and the **Arena model**'s stone, leaned toward the theme while its materials stay distinct). The square highlights and the meaning-carrying colours (health, values, errors and losses) are the same in every theme. _Avoid:_ skin, UI theme (one theme covers both), palette (in code, the palette is every scene colour).
- **Home**: the part of the Play page only an **Account** sees, under the **Board preview** and **Ready card**: the **Rating**, the **Record**, **Win rate** and matches played, and the last few matches of the **Match history**. _Avoid:_ dashboard, main page.
- **Profile page**: the **Player hub** page about the **Account** itself: **Username**, member since, **Rating**, **Record** and the **Rating graph**. Only your own. _Avoid:_ account page, stats page.
- **Rating graph**: the line of an **Account**'s **Rating** over its recent **Match history**, oldest first. _Avoid:_ chart, Elo graph.
- **History screen**: the menu screen listing a logged-in **Account**'s **Match history**, newest first: win, loss or draw, opponent, reason, **Rating** change and when; opening a match shows its **Duel record**s. _Avoid:_ match list, games tab.
- **Settings**: the player's local preferences, stored in the browser: mouse sensitivity, invert Y, field of view, volume.
- **Outcome panel**: the screen after a duel saying who won it and what happened to the board. _Avoid:_ result screen (a **Result** is how the match ended).
- **Game over screen**: the screen after the match ends: the result, the duel tally, **Rematch**, Play again and Main menu. _Avoid:_ end screen, result screen.
- **Rematch**: a new match between the same two players, offered from the **Game over screen**; **Guests** and **Accounts** can both take part. It keeps the previous match's **Time control** and swaps **Side**s, and may be repeated after every match. The finished pairing is retained for 30 seconds after game over; offers do not extend that deadline, declining or either player leaving the screen (Main menu or Play again) ends rematch for both players, and either player disconnecting cancels it immediately (there is no rejoin into a finished match).
- **Muzzle**: the point at the barrel end of the first-person weapon where the client's own shot effects (tracer, muzzle flash) start. _Avoid:_ barrel tip.
- **Muzzle flash**: the round, inked cartoon "bang" drawn at the muzzle when a gun fires, once per trigger pull (a shotgun's pellets share one), held for three drawings, with the muzzle light.
- **Tracer**: the short inked streak that flies along a shot from the muzzle to where the shot ended, sized and tinted by the gun; one per pellet for a shotgun.
- **Dust**: the cartoon smoke balls kicked up at a duelist's feet: small white puffs kicked back from the opponent's feet as it walks, one per step, and a ring when anyone lands hard; cosmetic. _Avoid:_ smoke (that is the gunsmoke of an **Impact**).
- **Sound cue**: a named sound the game plays for one kind of event (a gunshot, a footstep, a check, a button press); it is played centred, or from a point in the arena when it comes from the opponent. _Avoid:_ SFX, sample (cues are synthesised, not recorded).
- **Impact**: what is drawn where a shot ended, when its tracer gets there: on the arena, sparks with stone chips and smoke (cover and walls) or a dirt kick (the floor), and a **Shot mark**; on the opponent, a **Hit burst**. Cosmetic. _Avoid:_ hit (a **Hit** is a shot that struck a duelist and dealt damage).
- **Shot mark**: the small dark inked hole a shot leaves on the arena where it ended; it fades after a few seconds. _Avoid:_ bullet hole, decal.
- **Hit burst**: the inked star in the opponent's piece colour, with a white flash of their body, drawn where a shot struck them. _Avoid:_ blood, hit marker (that is the crosshair's own hit confirmation).
- **Casing**: the brass shell the own gun throws out per trigger pull in first person; it bounces on the floor and fades. Cosmetic.
- **Key binding**: the keyboard key a player chose for one duel action (move forward, back, left, right, jump, trait, reload); stored per browser. _Avoid:_ hotkey, shortcut.
- **Debug stats**: the readout of tick, round-trip time and connection state; hidden by default, F3 toggles it. _Avoid:_ debug block, net graph.
- **Connection indicator**: the in-match readout of the smoothed round-trip time, graded good, fair or poor, with a warning when it stays poor. _Avoid:_ net graph (that is the **Debug stats**), lag meter.

- **Language**: the language the client's text is shown in (English or Brazilian Portuguese), from the player's choice in Settings, else the browser's preference. Player and arena names are never translated. _Avoid:_ locale (in prose), translation (for the setting).
## Networking

- **Session**: one WebSocket connection on the server, identified by a `session_id`. _Avoid:_ connection (client-side only).
- **Tick**: one fixed step of the server simulation (`TICK_RATE_HZ` per second). Drives the duel phase.
- **Input frame**: a client's FPS controls for one tick (`InputFrame`), numbered by `seq`.
- **Input budget**: how many of a duelist's queued input frames the server may apply; it grows by one each tick up to a small cap, so no client can move or recharge faster than the tick rate. Frames over it wait for later ticks. _Avoid:_ rate limit (that suggests dropping).
- **Ack**: the last input `seq` the server applied for a given player (`ack_input_seq`).
- **Snapshot**: server state of every networked entity after a tick, sent to each client; the enemy's trait, ammo and reload state are hidden in it.
- **NetId**: stable network id of an entity within a match.
- **Client error report**: a trimmed record of an uncaught error in a player's browser (message, stack, build, page path), sent to the server to be logged; it carries nothing that identifies the player. _Avoid:_ crash report, telemetry.
- **Report limit**: how many **Client error report**s the server accepts per minute, per client IP and in total; reports over it are dropped unlogged. _Avoid:_ attempt limit (that is logins and signups).
- **Socket limits**: what a **Session**'s connection must keep to: a largest message size, a rate of input frames and of other messages (messages over the rate are dropped unanswered), and an **Idle timeout**; a connection far over the rate, or sending an oversized message, is closed. _Avoid:_ rate limit (in prose), throttle (that is the **Attempt limit**), **Input budget** (that limits what a duel applies, not what a socket may send).
- **Idle timeout**: how long a connection may send nothing at all (not even an answer to the server's ping) before the server closes it. _Avoid:_ keepalive, heartbeat.
- **Metrics**: the server's live counts and totals (matches, duels, sockets, queues, failures), read privately by a collector; never shown to players. _Avoid:_ stats (players' records), analytics.
- **Prediction**: client applying its own inputs immediately, then **reconciling** against snapshots.
- **Interpolation**: client drawing remote entities slightly in the past, between two snapshots, by an adaptive delay on the server's tick timeline.
- **Interpolation delay**: how far behind the server's newest state remote duelists are drawn; adapts to the connection (≈ 50–150 ms). _Avoid:_ lag (that suggests lag compensation).
- **Motion state**: a duelist's position, velocity, whether it stands on the ground and its trait's state (cooldown, running dash); advanced one tick at a time by the shared movement step, identically on server and client. _Avoid:_ move state (a **Move** is a chess move).
- **Body animation**: a duelist's piece hopping while it walks, leaning into its motion, stretching as it rises and squashing when it lands. The server works it out each tick from the duelist's motion as its **Body pose**; the hitbox moves with it, and the client draws the opponent in it. _Avoid:_ smoothing (that is the own player's drawing).
- **Body pose**: a duelist's hop height, forward and sideways lean and height squash at one tick: server state, sent in snapshots, applied to both the drawn piece and its **Hitbox**. _Avoid:_ animation state, pose group (the drawing's node).
- **Smoothing**: client drawing its own predicted player between its last two ticks, so movement is as smooth as the display's frame rate. _Avoid:_ interpolation (that is for remote entities).
- **Lag compensation**: the server checking a shot against the duelists' rewound positions, so hits match what the shooter saw. _Avoid:_ lag comp, rollback netcode.
- **View tick**: the server tick a client's interpolated view was showing when it fired; sent with the input frame.
- **Rewind**: how far back before the processing tick a shot is checked, from the reported view tick, capped at 300 ms; requests beyond the cap clamp to it. _Avoid:_ backtracking.
