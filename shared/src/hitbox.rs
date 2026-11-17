//! Hitboxes: each piece kind's duel body as stacked vertical cylinders that
//! follow the piece model's silhouette, so a shot hits what the shooter
//! sees (a bishop's thin neck, a rook's wide base). Heights are metres above
//! the feet, up to the body height the client scales models to; radii come
//! from `client/scripts/measure-hitboxes.mjs` on the shipped chess set
//! (_tuning_; rerun it after changing the set). Movement keeps the uniform
//! collision body (`arena::BODY_HALF`).

use crate::chess::PieceKind;

/// One cylinder of a hitbox, around the duelist's vertical axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub bottom: f32,
    pub top: f32,
    pub radius: f32,
}

const fn seg(bottom: f32, top: f32, radius: f32) -> Segment {
    Segment {
        bottom,
        top,
        radius,
    }
}

const PAWN: [Segment; 3] = [
    seg(0.0, 0.45, 0.46),  // base
    seg(0.45, 0.95, 0.20), // neck
    seg(0.95, 1.8, 0.26),  // collar and head
];
const KNIGHT: [Segment; 2] = [
    seg(0.0, 1.6, 0.48), // base and horse head
    seg(1.6, 1.8, 0.28), // ears
];
const BISHOP: [Segment; 4] = [
    seg(0.0, 0.45, 0.31), // base
    seg(0.45, 0.9, 0.13), // stem
    seg(0.9, 1.4, 0.21),  // collar and mitre
    seg(1.4, 1.8, 0.10),  // tip
];
const ROOK: [Segment; 3] = [
    seg(0.0, 0.5, 0.52), // base
    seg(0.5, 1.3, 0.30), // tower
    seg(1.3, 1.8, 0.42), // battlements
];
const QUEEN: [Segment; 4] = [
    seg(0.0, 0.6, 0.37), // base
    seg(0.6, 1.1, 0.16), // stem
    seg(1.1, 1.6, 0.23), // collar and crown
    seg(1.6, 1.8, 0.12), // orb
];
const KING: [Segment; 4] = [
    seg(0.0, 0.4, 0.35), // base
    seg(0.4, 1.0, 0.15), // stem
    seg(1.0, 1.5, 0.19), // collar and crown
    seg(1.5, 1.8, 0.11), // cross
];

/// The hitbox of a duelist playing `kind`: segments from the feet up,
/// contiguous, the last ending at `BODY_HEIGHT`.
pub fn hitbox(kind: PieceKind) -> &'static [Segment] {
    match kind {
        PieceKind::Pawn => &PAWN,
        PieceKind::Knight => &KNIGHT,
        PieceKind::Bishop => &BISHOP,
        PieceKind::Rook => &ROOK,
        PieceKind::Queen => &QUEEN,
        PieceKind::King => &KING,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::BODY_HEIGHT;
    use PieceKind::*;

    const KINDS: [PieceKind; 6] = [Pawn, Knight, Bishop, Rook, Queen, King];

    /// Radius of `kind`'s hitbox at `height` above the feet.
    fn radius_at(kind: PieceKind, height: f32) -> f32 {
        hitbox(kind)
            .iter()
            .find(|s| s.bottom <= height && height < s.top)
            .map_or(0.0, |s| s.radius)
    }

    #[test]
    fn every_hitbox_stacks_from_the_feet_to_the_top_of_the_body() {
        for kind in KINDS {
            let h = hitbox(kind);
            assert_eq!(h[0].bottom, 0.0, "{kind:?}");
            assert_eq!(h[h.len() - 1].top, BODY_HEIGHT, "{kind:?}");
            for pair in h.windows(2) {
                assert_eq!(pair[0].top, pair[1].bottom, "{kind:?} has a gap");
            }
            for s in h {
                assert!(
                    s.bottom < s.top && s.radius > 0.0 && s.radius <= 0.55,
                    "{kind:?} {s:?}"
                );
            }
        }
    }

    #[test]
    fn hitboxes_follow_the_silhouettes() {
        // Thin stems: bishop, queen and king are slim at chest height.
        for kind in [Bishop, Queen, King] {
            assert!(radius_at(kind, 0.7) < 0.2, "{kind:?}");
        }
        // Wide bases: pawn, rook and knight reach past the old 0.4 cylinder.
        for kind in [Pawn, Rook, Knight] {
            assert!(radius_at(kind, 0.2) > 0.4, "{kind:?}");
        }
        // The knight's horse head is its widest part above the base.
        assert!(radius_at(Knight, 1.2) > radius_at(Rook, 1.2));
    }
}
