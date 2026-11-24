//! Hitboxes: each piece kind's duel body as stacked vertical elliptical
//! cylinders that follow the piece model's silhouette, so a shot hits what
//! the shooter sees (a bishop's thin neck, a rook's wide base, a knight's
//! head long front to back). Heights are metres above the feet, up to the
//! body height the client scales models to. The table is generated from the
//! shipped chess set by `client/scripts/measure-hitboxes.mjs` into
//! `shared/hitboxes.json` (plan tighter-hitboxes; rerun it after changing
//! the set). Each segment turns with the duelist's yaw, like the drawn
//! model. Movement keeps the uniform collision body (`arena::BODY_HALF`).

use std::{collections::HashMap, sync::LazyLock};

use serde::Deserialize;

use crate::chess::PieceKind;

/// One elliptical cylinder of a hitbox, around the duelist's vertical axis.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Segment {
    pub bottom: f32,
    pub top: f32,
    /// Half-width along the body's right (world x at yaw 0).
    pub rx: f32,
    /// Half-width along the body's facing axis (world z at yaw 0).
    pub rz: f32,
}

static TABLE: LazyLock<HashMap<PieceKind, Vec<Segment>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../hitboxes.json"))
        .unwrap_or_else(|e| panic!("shared/hitboxes.json: {e}"))
});

/// The hitbox of a duelist playing `kind`: segments from the feet up,
/// contiguous, the last ending at `BODY_HEIGHT`.
pub fn hitbox(kind: PieceKind) -> &'static [Segment] {
    TABLE
        .get(&kind)
        .unwrap_or_else(|| panic!("shared/hitboxes.json: no {kind:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::BODY_HEIGHT;
    use PieceKind::*;

    const KINDS: [PieceKind; 6] = [Pawn, Knight, Bishop, Rook, Queen, King];

    /// The segment of `kind`'s hitbox at `height` above the feet.
    fn at(kind: PieceKind, height: f32) -> Segment {
        *hitbox(kind)
            .iter()
            .find(|s| s.bottom <= height && height < s.top)
            .expect("inside the body")
    }

    /// Largest radius of `kind`'s hitbox at `height` above the feet.
    fn radius_at(kind: PieceKind, height: f32) -> f32 {
        let s = at(kind, height);
        s.rx.max(s.rz)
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
                    s.bottom < s.top && s.rx > 0.0 && s.rz > 0.0 && s.rx <= 0.65 && s.rz <= 0.65,
                    "{kind:?} {s:?}"
                );
            }
        }
    }

    #[test]
    fn hitboxes_follow_the_silhouettes() {
        // Thin stems: bishop, queen and king narrow under 0.2 m somewhere
        // between 0.5 and 1.2 m.
        for kind in [Bishop, Queen, King] {
            let stem = hitbox(kind)
                .iter()
                .filter(|s| s.top > 0.5 && s.bottom < 1.2)
                .map(|s| s.rx.max(s.rz))
                .fold(f32::INFINITY, f32::min);
            assert!(stem < 0.2, "{kind:?} {stem}");
        }
        // Wide bases: pawn, rook and knight reach past the old 0.4 cylinder.
        for kind in [Pawn, Rook, Knight] {
            assert!(radius_at(kind, 0.2) > 0.4, "{kind:?}");
        }
        // The knight's horse head is long front to back, thin side to side.
        let head = at(Knight, 1.0);
        assert!(head.rz > head.rx + 0.1, "{head:?}");
    }
}
