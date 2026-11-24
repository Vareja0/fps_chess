# ADR-0012: Glicko-2 ratings, updated after every match

Status: accepted (2026-11-24, plan [glicko-ratings](../plans/glicko-ratings.md), #30). Supersedes ADR-0009's placeholder Elo.

The placeholder Elo (K = 32, guests as a flat 1200) moves a brand-new account as slowly as a veteran, moves a
veteran as much against an unknown guest as against a known rival, and never lets a long-absent player catch up.
We replace it with **Glicko-2** (Glickman), with every match its own rating period (as lichess does): each account
carries a **Rating**, a **Rating deviation** and a volatility (τ = 0.5); the deviation grows with the days since the
account's last rated match (capped at 350); a **Guest** is an opponent rated 1200 with deviation 350, never written.

## Considered options

- **Elo with a K that falls with games played**: simple, but blind to how reliable the *opponent's* rating is (a
  guest or a returning player counts as fully known) and has no notion of inactivity.
- **Glicko-2, per match** (chosen): provisional players settle quickly, unknown opponents move a rating little,
  inactivity widens the deviation; three numbers per account; a standard, published algorithm with reference values.
- **TrueSkill**: built for teams and many players per match; overkill for 1v1 and patent-encumbered historically.

## Consequences

- `progress` gains `rating_deviation`, `volatility` and `last_rated_at`; `rating` stays an integer (rounded after each
  update). The update starts from that integer, so up to half a point is dropped per match: accepted (deliberate; do not
  "fix" it by storing a float rating without revisiting this ADR). Existing accounts keep their rating; their deviation is set from games played (350 → 150 at 30 games).
- The client shows a **Provisional rating** with "?" (deviation > 110); `/api/me` and the account summary carry
  `provisional`.
- Match history keeps integer ratings before and after; old matches are not recomputed.
- One rating for every time control remains (per-category ratings are #43).
