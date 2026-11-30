//! The bot's duel harness (plan bot D12, S1): two `DuelBrain`s fight a real,
//! seeded `Duel` on a fake clock, each fed what its player would be sent.

use shared::{
    arena::Arena,
    chess::{Color, Piece, PieceKind},
    protocol::{Difficulty, DuelRole, WeaponView},
    weapons::{stats, WeaponKind},
    TICK_RATE_HZ,
};
use tokio::time::{Duration, Instant};

use super::duel::{DuelBrain, DuelSetup};
use crate::game::duel::{Due, Duel, Entrant, Tick};

fn weapon_view(kind: WeaponKind) -> WeaponView {
    let s = stats(kind);
    WeaponView {
        kind,
        interval_ticks: s.interval_ticks,
        magazine: s.magazine,
        reload_ticks: s.reload_ticks,
    }
}

/// Who wins a duel in `arena` between White's `attacker` and Black's
/// `defender`, each a piece played at a level. Deterministic per `seed`.
pub fn duel(
    arena: &Arena,
    attacker: (PieceKind, Difficulty),
    defender: (PieceKind, Difficulty),
    seed: u64,
) -> DuelRole {
    let t0 = Instant::now();
    let a = Piece {
        color: Color::White,
        kind: attacker.0,
    };
    let d = Piece {
        color: Color::Black,
        kind: defender.0,
    };
    let entrant = |side, net_id| Entrant {
        side,
        name: format!("bot{net_id}"),
        net_id,
        ack: 0,
    };
    let mut fight = Duel::start_seeded(
        a,
        d,
        [entrant(Color::White, 1), entrant(Color::Black, 2)],
        arena.clone(),
        t0,
        seed,
    );
    let mut brains = [
        (Color::White, attacker.1, a.kind),
        (Color::Black, defender.1, d.kind),
    ]
    .map(|(side, level, piece)| {
        let view = fight.view(side, t0);
        let setup = DuelSetup {
            arena: view.arena,
            me: view.entity_id,
            piece,
            weapon: weapon_view(view.weapon),
            spawn_pos: view.spawn_pos,
            spawn_yaw: view.spawn_yaw,
            countdown_ms: view.countdown.as_millis() as u64,
        };
        let salt = if side == Color::White { 1 } else { 2 };
        (
            side,
            DuelBrain::new(setup, level, seed.wrapping_mul(31).wrapping_add(salt)),
        )
    });
    let dt = Duration::from_secs(1) / TICK_RATE_HZ;
    for n in 1u64.. {
        let now = t0 + dt * n as u32;
        if let Some(Due::Over(outcome)) = fight.due(now) {
            return outcome.winner;
        }
        match fight.tick(n, now) {
            Tick::Over(outcome) => return outcome.winner,
            Tick::Snapshot { entities, shots } => {
                for (side, brain) in &mut brains {
                    let seen = fight.visible_to(*side, &entities);
                    let mut frame = brain.on_snapshot(&seen, &shots);
                    frame.seq = n as u32;
                    frame.view_tick = n;
                    fight.input(*side, frame);
                }
            }
        }
    }
    unreachable!("a duel always ends by its time limit")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hard's share of wins over Easy, rook against rook, `seeds` duels per
    /// arena and per role.
    fn hard_share(arenas: &[Arena], seeds: u64) -> f64 {
        let (mut hard, mut total) = (0, 0);
        for arena in arenas {
            for seed in 0..seeds {
                let rook = PieceKind::Rook;
                let w = duel(
                    arena,
                    (rook, Difficulty::Hard),
                    (rook, Difficulty::Easy),
                    seed,
                );
                hard += (w == DuelRole::Attacker) as u32;
                let w = duel(
                    arena,
                    (rook, Difficulty::Easy),
                    (rook, Difficulty::Hard),
                    seed,
                );
                hard += (w == DuelRole::Defender) as u32;
                total += 2;
            }
        }
        f64::from(hard) / f64::from(total)
    }

    // S1
    #[test]
    fn hard_beats_easy() {
        use shared::arena::{crossroads, crucible, split};
        let share = hard_share(&[crucible(), crossroads(), split()], 8);
        println!("Hard won {:.0} %", share * 100.0);
        assert!(share >= 0.65, "Hard won {:.0} %", share * 100.0);
    }

    /// The win-rate table for tuning (plan bot D12):
    /// `cargo test -p server bot_win_rates -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn bot_win_rates() {
        use Difficulty::*;
        let levels = [Easy, Normal, Hard];
        for arena in shared::arena::pool() {
            println!("{}", arena.name);
            for a in levels {
                for d in levels {
                    let seeds = 20;
                    let wins = (0..seeds)
                        .filter(|s| {
                            duel(&arena, (PieceKind::Rook, a), (PieceKind::Rook, d), *s)
                                == DuelRole::Attacker
                        })
                        .count();
                    println!("  {a:?} attacking {d:?}: attacker wins {wins}/{seeds}");
                }
            }
        }
    }
}
