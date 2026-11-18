//! Weapon tiers: one data table of every weapon's stats, all values
//! _tuning_ (docs/game-design.md "Weapon tiers"; plan: docs/plans/weapons.md).
//! The server fires with it; clients get the stats they need in the duel
//! phase, so this table is not mirrored by hand.

use serde::{Deserialize, Serialize};

use crate::chess::PieceKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeaponKind {
    Pistol,
    Shotgun,
    Smg,
    AssaultRifle,
    Heavy,
}

/// One weapon's stats. Ticks are applied input frames (one per server tick,
/// 30 Hz, at the honest rate: plan per-frame-fire D1), distances metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaponStats {
    /// 1 (weakest) .. 4, following piece value.
    pub tier: u8,
    /// Damage of one shot before falloff.
    pub damage: u32,
    /// Shots released by one trigger pull (shotgun pellets).
    pub pellets: u32,
    /// Frames between two trigger pulls.
    pub interval_ticks: u32,
    /// Half-angle of the spread cone, degrees.
    pub spread_deg: f32,
    /// Full damage up to `near`, falling linearly to `min` x damage at `far`.
    pub near: f32,
    pub far: f32,
    pub min: f32,
    /// Trigger pulls per magazine.
    pub magazine: u32,
    pub reload_ticks: u32,
}

const PISTOL: WeaponStats = WeaponStats {
    tier: 1,
    damage: 15,
    pellets: 1,
    interval_ticks: 12,
    spread_deg: 0.25,
    near: 15.0,
    far: 40.0,
    min: 0.5,
    magazine: 8,
    reload_ticks: 45,
};
const SHOTGUN: WeaponStats = WeaponStats {
    tier: 2,
    damage: 8,
    pellets: 8,
    interval_ticks: 27,
    spread_deg: 6.0,
    near: 6.0,
    far: 20.0,
    min: 0.2,
    magazine: 5,
    reload_ticks: 75,
};
const SMG: WeaponStats = WeaponStats {
    tier: 2,
    damage: 9,
    pellets: 1,
    interval_ticks: 3,
    spread_deg: 1.8,
    near: 12.0,
    far: 35.0,
    min: 0.5,
    magazine: 30,
    reload_ticks: 60,
};
const ASSAULT_RIFLE: WeaponStats = WeaponStats {
    tier: 3,
    damage: 14,
    pellets: 1,
    interval_ticks: 4,
    spread_deg: 0.9,
    near: 25.0,
    far: 60.0,
    min: 0.6,
    magazine: 25,
    reload_ticks: 66,
};
const HEAVY: WeaponStats = WeaponStats {
    tier: 4,
    damage: 18,
    pellets: 1,
    interval_ticks: 4,
    spread_deg: 1.2,
    near: 30.0,
    far: 70.0,
    min: 0.7,
    magazine: 60,
    reload_ticks: 105,
};

/// The weapon a piece duels with (king: assault rifle, like the rook).
pub fn weapon_for(piece: PieceKind) -> WeaponKind {
    match piece {
        PieceKind::Pawn => WeaponKind::Pistol,
        PieceKind::Knight => WeaponKind::Shotgun,
        PieceKind::Bishop => WeaponKind::Smg,
        PieceKind::Rook | PieceKind::King => WeaponKind::AssaultRifle,
        PieceKind::Queen => WeaponKind::Heavy,
    }
}

pub fn stats(kind: WeaponKind) -> &'static WeaponStats {
    match kind {
        WeaponKind::Pistol => &PISTOL,
        WeaponKind::Shotgun => &SHOTGUN,
        WeaponKind::Smg => &SMG,
        WeaponKind::AssaultRifle => &ASSAULT_RIFLE,
        WeaponKind::Heavy => &HEAVY,
    }
}

/// Damage multiplier at distance `d`: 1 up to `near`, `min` from `far` on.
pub fn falloff(w: &WeaponStats, d: f32) -> f32 {
    let t = ((d - w.near) / (w.far - w.near)).clamp(0.0, 1.0);
    1.0 - t * (1.0 - w.min)
}

/// Damage of one shot that hits at distance `d`: at least 1.
pub fn shot_damage(w: &WeaponStats, d: f32) -> u32 {
    ((w.damage as f32 * falloff(w, d)).round() as u32).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use PieceKind::*;
    use WeaponKind::*;

    const ALL: [WeaponKind; 5] = [Pistol, Shotgun, Smg, AssaultRifle, Heavy];

    #[test]
    fn each_piece_has_its_tiers_weapon() {
        assert_eq!(weapon_for(Pawn), Pistol);
        assert_eq!(weapon_for(Knight), Shotgun);
        assert_eq!(weapon_for(Bishop), Smg);
        assert_eq!(weapon_for(Rook), AssaultRifle);
        assert_eq!(weapon_for(Queen), Heavy);
        assert_eq!(weapon_for(King), AssaultRifle);
    }

    #[test]
    fn tiers_follow_piece_value() {
        let tier = |k| stats(k).tier;
        assert_eq!(
            [
                tier(Pistol),
                tier(Shotgun),
                tier(Smg),
                tier(AssaultRifle),
                tier(Heavy)
            ],
            [1, 2, 2, 3, 4]
        );
    }

    #[test]
    fn every_stat_is_positive_and_only_the_shotgun_fires_pellets() {
        for k in ALL {
            let w = stats(k);
            assert!(w.damage > 0 && w.interval_ticks > 0 && w.magazine > 0 && w.reload_ticks > 0);
            assert!(w.spread_deg > 0.0 && w.near > 0.0 && w.far > w.near);
            assert!(w.min > 0.0 && w.min <= 1.0);
            assert_eq!(w.pellets, if k == Shotgun { 8 } else { 1 });
        }
    }

    #[test]
    fn damage_falls_off_linearly_between_near_and_far() {
        let rifle = stats(AssaultRifle);
        assert_eq!(falloff(rifle, 10.0), 1.0);
        assert_eq!(falloff(rifle, 25.0), 1.0);
        assert!((falloff(rifle, 42.5) - 0.8).abs() < 1e-6);
        assert_eq!(falloff(rifle, 60.0), 0.6);
        assert_eq!(falloff(rifle, 100.0), 0.6);
        assert_eq!(falloff(stats(Pistol), 40.0), 0.5);
    }

    #[test]
    fn shot_damage_rounds_and_never_drops_below_one() {
        assert_eq!(shot_damage(stats(AssaultRifle), 5.0), 14);
        assert_eq!(shot_damage(stats(AssaultRifle), 60.0), 8);
        assert_eq!(shot_damage(stats(Shotgun), 40.0), 2);
        assert_eq!(shot_damage(stats(Pistol), 40.0), 8);
        let weak = WeaponStats {
            damage: 1,
            min: 0.1,
            ..*stats(Pistol)
        };
        assert_eq!(shot_damage(&weak, 1000.0), 1);
    }
}
