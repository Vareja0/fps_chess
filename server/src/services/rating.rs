//! Glicko-2 ratings (plan glicko-ratings, ADR-0012): Glickman's "Example of
//! the Glicko-2 system", each match its own rating period. Pure.

/// System constant: how much the volatility may change (D1).
const TAU: f64 = 0.5;
/// Glicko-2 scale factor (paper step 2).
const SCALE: f64 = 173.7178;
/// The paper's centre of the scale (only differences matter).
const CENTRE: f64 = 1500.0;
/// Convergence tolerance and iteration cap of the volatility search (step 5).
const EPSILON: f64 = 1e-6;
const MAX_ITERATIONS: usize = 100;
/// The widest a **Rating deviation** gets (fresh, guests, long inactivity).
pub const MAX_DEVIATION: f64 = 350.0;
/// Above this the rating is a **Provisional rating** (D6).
pub const PROVISIONAL_ABOVE: f64 = 110.0;

/// An account's (or a guest's) rating, **Rating deviation** and volatility.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glicko {
    pub rating: f64,
    pub deviation: f64,
    pub volatility: f64,
}

impl Glicko {
    /// All three numbers are finite (the update's guard, plan glicko-ratings D8).
    pub fn is_finite(&self) -> bool {
        self.rating.is_finite() && self.deviation.is_finite() && self.volatility.is_finite()
    }
}

/// A new account (D2).
pub const FRESH: Glicko = Glicko {
    rating: 1200.0,
    deviation: MAX_DEVIATION,
    volatility: 0.06,
};
/// A guest as an opponent: rated 1200, strength unknown (D3).
pub const GUEST: Glicko = FRESH;

/// `player` after one rating period with these results (opponent, score 1 /
/// 0.5 / 0). Steps 2-8 of the paper; may return non-finite values on
/// non-finite input (the caller guards, D8).
pub fn update(player: Glicko, results: &[(Glicko, f64)]) -> Glicko {
    let mu = (player.rating - CENTRE) / SCALE;
    let phi = player.deviation / SCALE;
    let sigma = player.volatility;
    if results.is_empty() {
        return player;
    }
    // Step 3 and 4: the estimated variance v and improvement delta.
    let g = |phi_j: f64| 1.0 / (1.0 + 3.0 * phi_j * phi_j / (std::f64::consts::PI.powi(2))).sqrt();
    let mut inv_v = 0.0;
    let mut sum = 0.0;
    for (o, score) in results {
        let mu_j = (o.rating - CENTRE) / SCALE;
        let g_j = g(o.deviation / SCALE);
        let e = 1.0 / (1.0 + (-g_j * (mu - mu_j)).exp());
        inv_v += g_j * g_j * e * (1.0 - e);
        sum += g_j * (score - e);
    }
    let v = 1.0 / inv_v;
    let delta = v * sum;
    // Step 5: the new volatility (Illinois algorithm).
    let a = (sigma * sigma).ln();
    let f = |x: f64| {
        let ex = x.exp();
        let d = phi * phi + v + ex;
        ex * (delta * delta - phi * phi - v - ex) / (2.0 * d * d) - (x - a) / (TAU * TAU)
    };
    let mut big_a = a;
    let mut big_b = if delta * delta > phi * phi + v {
        (delta * delta - phi * phi - v).ln()
    } else {
        let mut k = 1.0;
        while f(a - k * TAU) < 0.0 && k < MAX_ITERATIONS as f64 {
            k += 1.0;
        }
        a - k * TAU
    };
    let (mut f_a, mut f_b) = (f(big_a), f(big_b));
    for _ in 0..MAX_ITERATIONS {
        if (big_b - big_a).abs() <= EPSILON {
            break;
        }
        let big_c = big_a + (big_a - big_b) * f_a / (f_b - f_a);
        let f_c = f(big_c);
        if f_c * f_b <= 0.0 {
            big_a = big_b;
            f_a = f_b;
        } else {
            f_a /= 2.0;
        }
        big_b = big_c;
        f_b = f_c;
    }
    let sigma_new = (big_a / 2.0).exp();
    // Steps 6-8: the new deviation and rating.
    let phi_star = (phi * phi + sigma_new * sigma_new).sqrt();
    let phi_new = 1.0 / (1.0 / (phi_star * phi_star) + 1.0 / v).sqrt();
    let mu_new = mu + phi_new * phi_new * sum;
    Glicko {
        rating: mu_new * SCALE + CENTRE,
        deviation: phi_new * SCALE,
        volatility: sigma_new,
    }
}

/// `g` after `days` without a rated match: its deviation grows as over that
/// many one-day rating periods, never past `MAX_DEVIATION` (D5). No growth for
/// zero, negative or non-finite days.
pub fn age(g: Glicko, days: f64) -> Glicko {
    if !(days.is_finite() && days > 0.0) {
        return g;
    }
    let phi = g.deviation / SCALE;
    let grown = (phi * phi + days * g.volatility * g.volatility).sqrt() * SCALE;
    Glicko {
        deviation: grown.min(MAX_DEVIATION),
        ..g
    }
}

/// Is a rating with this deviation a **Provisional rating** (D6)?
pub fn provisional(deviation: f64) -> bool {
    deviation > PROVISIONAL_ABOVE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(rating: f64, deviation: f64, volatility: f64) -> Glicko {
        Glicko {
            rating,
            deviation,
            volatility,
        }
    }

    #[test]
    fn g1_glickmans_worked_example() {
        let p = update(
            g(1500.0, 200.0, 0.06),
            &[
                (g(1400.0, 30.0, 0.06), 1.0),
                (g(1550.0, 100.0, 0.06), 0.0),
                (g(1700.0, 300.0, 0.06), 0.0),
            ],
        );
        assert!((p.rating - 1464.06).abs() < 0.01, "{p:?}");
        assert!((p.deviation - 151.52).abs() < 0.01, "{p:?}");
        assert!((p.volatility - 0.05999).abs() < 0.00001, "{p:?}");
    }

    #[test]
    fn g1b_an_even_match_converges() {
        let p = update(FRESH, &[(FRESH, 1.0)]);
        assert!(p.volatility.is_finite() && p.volatility > 0.0, "{p:?}");
    }

    #[test]
    fn g1c_extreme_gaps_stay_finite() {
        for (a, b, s) in [
            (g(4200.0, 30.0, 0.06), g(1200.0, 30.0, 0.06), 0.0),
            (g(1200.0, 350.0, 0.06), g(4200.0, 30.0, 0.06), 1.0),
        ] {
            let p = update(a, &[(b, s)]);
            assert!(
                p.rating.is_finite() && p.deviation.is_finite() && p.volatility.is_finite(),
                "{p:?}"
            );
        }
    }

    #[test]
    fn g2_equal_players_trade_the_same_amount() {
        let winner = update(FRESH, &[(FRESH, 1.0)]);
        let loser = update(FRESH, &[(FRESH, 0.0)]);
        assert!(winner.rating > 1200.0);
        assert!(((winner.rating - 1200.0) - (1200.0 - loser.rating)).abs() < 1e-9);
        assert!(winner.deviation < 350.0 && loser.deviation < 350.0);
    }

    #[test]
    fn g3_a_draw_between_equals_changes_no_rating() {
        let p = update(FRESH, &[(FRESH, 0.5)]);
        assert!((p.rating - 1200.0).abs() < 1e-9, "{p:?}");
        assert!(p.deviation < 350.0);
    }

    #[test]
    fn g4_an_unsure_rating_moves_more() {
        let opponent = g(1500.0, 60.0, 0.06);
        let unsure = update(g(1500.0, 350.0, 0.06), &[(opponent, 1.0)]);
        let settled = update(g(1500.0, 60.0, 0.06), &[(opponent, 1.0)]);
        assert!(unsure.rating - 1500.0 > settled.rating - 1500.0);
    }

    #[test]
    fn g5_a_loss_or_draw_against_a_guest_costs_less() {
        // The guest's strength is unknown (deviation 350), so a result against
        // it tells less: losing or drawing to one moves the account less than
        // the same result against a known 1200 player.
        let me = g(1500.0, 60.0, 0.06);
        let known = g(1200.0, 60.0, 0.06);
        for score in [0.0, 0.5] {
            let vs_guest = update(me, &[(GUEST, score)]);
            let vs_known = update(me, &[(known, score)]);
            assert!(
                (vs_guest.rating - 1500.0).abs() < (vs_known.rating - 1500.0).abs(),
                "score {score}: {vs_guest:?} {vs_known:?}"
            );
        }
    }

    #[test]
    fn g6_inactivity_widens_the_deviation_up_to_350() {
        let me = g(1500.0, 50.0, 0.06);
        assert_eq!(age(me, 0.0), me);
        assert_eq!(age(me, -3.0), me);
        assert_eq!(age(me, f64::NAN), me);
        let day = age(me, 1.0).deviation;
        let month = age(me, 30.0).deviation;
        assert!(50.0 < day && day < month, "{day} {month}");
        assert_eq!(age(me, 1e9).deviation, MAX_DEVIATION);
    }

    #[test]
    fn g7_provisional_above_110() {
        assert!(!provisional(110.0));
        assert!(provisional(110.1));
    }
}
