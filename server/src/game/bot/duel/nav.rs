//! The bot's map of an arena (plan bot D6): a 0.5 m walkable grid made from
//! the arena's boxes when a duel starts, and A* paths over it. Each cell
//! stands at a height (the floor, a low box's top, a ramp's surface): a
//! path steps up at most `STEP_UP`, and may drop any height.

use std::{cmp::Reverse, collections::BinaryHeap};

use shared::{
    arena::{Arena, BODY_HALF, BODY_HEIGHT},
    movement::STEP_UP,
};

/// A cell's side, metres.
pub const CELL: f32 = 0.5;

/// A grid cell: (column along x, row along z).
pub type Cell = (usize, usize);

pub struct NavGrid {
    /// The x/z of cell (0, 0)'s low corner.
    origin: [f32; 2],
    cols: usize,
    rows: usize,
    walk: Vec<bool>,
    /// Each cell's standing height.
    height: Vec<f32>,
}

/// Box tops up to this high count as floors to stand on (platforms reached
/// by ramps).
const PLATFORM_MAX: f32 = 1.2;

impl NavGrid {
    /// The grid over the boxes' x/z extent; a cell is blocked when a body on
    /// its centre would meet a box (one that is not stepped over and not
    /// walked under).
    pub fn new(arena: &Arena) -> Self {
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        let extents = arena
            .boxes
            .iter()
            .map(|b| (b.min, b.max))
            .chain(arena.ramps.iter().map(|r| (r.min, r.max)))
            .chain(arena.spawns.iter().map(|s| (*s, *s)));
        for (min, max) in extents {
            lo = [lo[0].min(min[0]), lo[1].min(min[2])];
            hi = [hi[0].max(max[0]), hi[1].max(max[2])];
        }
        let cols = (((hi[0] - lo[0]) / CELL).ceil() as usize).max(1);
        let rows = (((hi[1] - lo[1]) / CELL).ceil() as usize).max(1);
        let mut walk = vec![true; cols * rows];
        let mut height = vec![0.0; cols * rows];
        for row in 0..rows {
            for col in 0..cols {
                let (cx, cz) = (
                    lo[0] + (col as f32 + 0.5) * CELL,
                    lo[1] + (row as f32 + 0.5) * CELL,
                );
                let inside = |min: [f32; 3], max: [f32; 3]| {
                    cx >= min[0] && cx <= max[0] && cz >= min[2] && cz <= max[2]
                };
                let h = arena
                    .boxes
                    .iter()
                    .filter(|b| b.max[1] <= PLATFORM_MAX && inside(b.min, b.max))
                    .map(|b| b.max[1])
                    .chain(
                        arena
                            .ramps
                            .iter()
                            .filter(|r| inside(r.min, r.max))
                            .map(|r| r.surface(cx, cz)),
                    )
                    .fold(0.0_f32, f32::max);
                // A body standing on the cell's centre.
                let (x0, z0) = (cx - BODY_HALF, cz - BODY_HALF);
                let (x1, z1) = (cx + BODY_HALF, cz + BODY_HALF);
                let blocked = arena.boxes.iter().any(|b| {
                    b.min[1] < h + BODY_HEIGHT
                        && b.max[1] > h + STEP_UP
                        && x0 < b.max[0]
                        && x1 > b.min[0]
                        && z0 < b.max[2]
                        && z1 > b.min[2]
                });
                walk[row * cols + col] = !blocked;
                height[row * cols + col] = h;
            }
        }
        Self {
            origin: lo,
            cols,
            rows,
            walk,
            height,
        }
    }

    /// The cell under (x, z), if on the grid.
    pub fn cell_at(&self, pos: [f32; 3]) -> Option<Cell> {
        let col = ((pos[0] - self.origin[0]) / CELL).floor();
        let row = ((pos[2] - self.origin[1]) / CELL).floor();
        (col >= 0.0 && row >= 0.0 && (col as usize) < self.cols && (row as usize) < self.rows)
            .then_some((col as usize, row as usize))
    }

    /// A cell's centre, at its standing height.
    pub fn centre(&self, c: Cell) -> [f32; 3] {
        [
            self.origin[0] + (c.0 as f32 + 0.5) * CELL,
            self.height[c.1 * self.cols + c.0],
            self.origin[1] + (c.1 as f32 + 0.5) * CELL,
        ]
    }

    pub fn walkable(&self, c: Cell) -> bool {
        c.0 < self.cols && c.1 < self.rows && self.walk[c.1 * self.cols + c.0]
    }

    /// Every walkable cell.
    pub fn cells(&self) -> impl Iterator<Item = Cell> + '_ {
        (0..self.rows)
            .flat_map(move |r| (0..self.cols).map(move |c| (c, r)))
            .filter(|c| self.walkable(*c))
    }

    /// The walkable cell nearest to `pos` (itself when walkable).
    pub fn nearest_walkable(&self, pos: [f32; 3]) -> Option<Cell> {
        let dist = |c: Cell| {
            let p = self.centre(c);
            (p[0] - pos[0]).powi(2) + (p[2] - pos[2]).powi(2)
        };
        match self.cell_at(pos) {
            Some(c) if self.walkable(c) => Some(c),
            _ => self.cells().min_by(|a, b| dist(*a).total_cmp(&dist(*b))),
        }
    }

    /// Neighbours of `c` with their step cost (×1000): 8 ways, diagonals only
    /// when both sides are walkable (no corner cutting).
    fn neighbours(&self, c: Cell) -> impl Iterator<Item = (Cell, u32)> + '_ {
        const STEPS: [(i32, i32); 8] = [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ];
        STEPS.into_iter().filter_map(move |(dx, dz)| {
            let at = |x: i32, z: i32| -> Option<Cell> {
                let (x, z) = (c.0 as i32 + x, c.1 as i32 + z);
                (x >= 0 && z >= 0)
                    .then_some((x as usize, z as usize))
                    .filter(|n| self.walkable(*n))
            };
            let n = at(dx, dz)?;
            let rise = self.height[n.1 * self.cols + n.0] - self.height[c.1 * self.cols + c.0];
            if rise > STEP_UP + 0.05 {
                return None;
            }
            if dx != 0 && dz != 0 {
                at(dx, 0)?;
                at(0, dz)?;
                Some((n, 1414))
            } else {
                Some((n, 1000))
            }
        })
    }

    /// The cells from `from`'s to `to`'s (or the walkable cell nearest
    /// either), both included; `None` when they are not connected.
    pub fn path(&self, from: [f32; 3], to: [f32; 3]) -> Option<Vec<Cell>> {
        let start = self.nearest_walkable(from)?;
        let goal = self.nearest_walkable(to)?;
        let h = |c: Cell| {
            let (dx, dz) = (c.0.abs_diff(goal.0) as u32, c.1.abs_diff(goal.1) as u32);
            1000 * dx.max(dz) + 414 * dx.min(dz)
        };
        let index = |c: Cell| c.1 * self.cols + c.0;
        let mut cost = vec![u32::MAX; self.walk.len()];
        let mut came = vec![usize::MAX; self.walk.len()];
        let mut open = BinaryHeap::new();
        cost[index(start)] = 0;
        open.push(Reverse((h(start), start)));
        while let Some(Reverse((_, c))) = open.pop() {
            if c == goal {
                let mut path = vec![c];
                let mut i = index(c);
                while came[i] != usize::MAX {
                    i = came[i];
                    path.push((i % self.cols, i / self.cols));
                }
                path.reverse();
                return Some(path);
            }
            let here = cost[index(c)];
            for (n, step) in self.neighbours(c) {
                let through = here + step;
                if through < cost[index(n)] {
                    cost[index(n)] = through;
                    came[index(n)] = index(c);
                    open.push(Reverse((through + h(n), n)));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // B1
    #[test]
    fn crucible_has_walkable_spawns_blocked_walls_and_a_path_between_spawns() {
        let arena = shared::arena::crucible();
        let grid = NavGrid::new(&arena);
        let [white, black] = arena.spawns;
        for spawn in [white, black] {
            assert!(grid.walkable(grid.cell_at(spawn).unwrap()), "{spawn:?}");
        }
        // The middle of a tall, wide box is blocked.
        let wall = arena
            .boxes
            .iter()
            .find(|b| {
                b.min[1] < 0.5
                    && b.max[1] > 2.0
                    && b.max[0] - b.min[0] > 0.5
                    && b.max[2] - b.min[2] > 0.5
            })
            .expect("a wall-like box");
        let mid = [
            (wall.min[0] + wall.max[0]) / 2.0,
            0.0,
            (wall.min[2] + wall.max[2]) / 2.0,
        ];
        if let Some(c) = grid.cell_at(mid) {
            assert!(!grid.walkable(c));
        }
        let path = grid.path(white, black).expect("the spawns are connected");
        assert_eq!(path.first(), grid.cell_at(white).as_ref());
        assert_eq!(path.last(), grid.cell_at(black).as_ref());
        for pair in path.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            assert!(grid.walkable(b));
            let (dx, dz) = (a.0.abs_diff(b.0), a.1.abs_diff(b.1));
            assert!(dx <= 1 && dz <= 1 && dx + dz > 0, "{a:?} -> {b:?}");
            if dx == 1 && dz == 1 {
                assert!(
                    grid.walkable((b.0, a.1)) && grid.walkable((a.0, b.1)),
                    "corner cut at {a:?}"
                );
            }
        }
    }

    #[test]
    fn every_pool_arena_connects_its_spawns() {
        for arena in shared::arena::pool() {
            let grid = NavGrid::new(&arena);
            assert!(
                grid.path(arena.spawns[0], arena.spawns[1]).is_some(),
                "{}",
                arena.name
            );
        }
    }
}
