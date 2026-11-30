//! The bot's chess (plan bot D4, D5, D14): its own copy of the game, fed
//! from what a player is told, and the search that picks its moves.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use cozy_chess as cc;
use rand::Rng;
use shared::{
    chess::{Board, ChessMove, Color, PieceKind},
    protocol::{Difficulty, DuelRole},
};

use super::difficulty;
use crate::rules::{external, failed_capture_board, ChessGame, DuelWinner, MoveKind};

/// A mate's score; the shortest mate scores highest (minus its ply).
const MATE: i32 = 100_000;
const INF: i32 = 1_000_000;
/// Below this a score is a mate, and no noise is added to it.
const MATE_BOUND: i32 = MATE - 1_000;

/// How to think about one move (plan bot D4, D5).
pub struct Think<'a> {
    pub depth: u8,
    /// Up to this many centipawns of noise on each root move's score.
    pub noise_cp: i32,
    /// When to stop deepening; depth 1 always completes.
    pub deadline: Option<Instant>,
    /// **Duel odds** of an attacker beating a defender, given whether the
    /// searching side attacks; `None`: captures always win.
    pub odds: Option<&'a Odds>,
    /// Set from outside to stop early (an aborted search, plan bot D1);
    /// depth 1 still completes.
    pub cancel: Option<&'a AtomicBool>,
}

/// **Duel odds**: (attacker, defender, the searching side attacks) → the
/// chance the attacker wins.
pub type Odds = dyn Fn(PieceKind, PieceKind, bool) -> f64 + Sync;

/// The duels the bot fought in this match.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DuelTally {
    pub won: u32,
    pub lost: u32,
}

/// **Duel odds** (plan bot D5): 0.5 + 0.1 per **Weapon tier** of gap,
/// shifted by the bot's duels this match (a Beta(2, 2) prior) when given,
/// in its favour as attacker and against it as defender; within [0.15, 0.85].
pub fn duel_odds(
    attacker: PieceKind,
    defender: PieceKind,
    bot_attacks: bool,
    tally: Option<DuelTally>,
) -> f64 {
    let tier = |k| f64::from(shared::weapons::stats(shared::weapons::weapon_for(k)).tier);
    let base = 0.5 + 0.1 * (tier(attacker) - tier(defender));
    let shift = tally.map_or(0.0, |t| {
        f64::from(2 + t.won) / f64::from(4 + t.won + t.lost) - 0.5
    });
    let p = if bot_attacks {
        base + shift
    } else {
        base - shift
    };
    p.clamp(0.15, 0.85)
}

/// How long to think (plan bot D4): min(cap, left / 30 + increment), at
/// least 50 ms, in whole milliseconds.
pub fn think_budget(level: Difficulty, left: Duration, increment: Duration) -> Duration {
    let want = (left / 30 + increment).min(difficulty::chess(level).cap);
    Duration::from_millis(want.as_millis() as u64).max(Duration::from_millis(50))
}

/// The move to play, or `None` without legal moves. An exposed king (the
/// only legal moves take it) is taken at once.
pub fn choose(game: &ChessGame, think: &Think, rng: &mut impl Rng) -> Option<ChessMove> {
    let legal = game.legal_moves();
    let first = *legal.first()?;
    let Some(board) = game.engine_board() else {
        return Some(first);
    };
    let roots = ordered(board);
    let mut search = Search {
        deadline: think.deadline,
        odds: think.odds,
        cancel: think.cancel,
        root: board.side_to_move(),
        nodes: 0,
        stopped: false,
        may_stop: false,
    };
    let mut best = roots[0];
    for depth in 1..=think.depth.max(1) {
        search.may_stop = depth > 1;
        let mut scored = Vec::with_capacity(roots.len());
        let mut alpha = -INF;
        for &m in &roots {
            // Noise needs every root score exact; without it, a bound will do.
            let window = if think.noise_cp > 0 { -INF } else { alpha };
            let v = search.move_value(board, m, depth, window, INF, 0);
            if search.stopped {
                break;
            }
            alpha = alpha.max(v);
            scored.push((m, v));
        }
        if search.stopped {
            break;
        }
        let noisy = scored.into_iter().map(|(m, v)| {
            let n = if think.noise_cp > 0 && v.abs() < MATE_BOUND {
                rng.gen_range(-think.noise_cp..=think.noise_cp)
            } else {
                0
            };
            (m, v + n)
        });
        // The first of equal scores wins: stable for a fixed seed.
        let mut top = -INF - 1;
        for (m, v) in noisy {
            if v > top {
                top = v;
                best = m;
            }
        }
    }
    Some(external(board, best))
}

struct Search<'a> {
    deadline: Option<Instant>,
    odds: Option<&'a Odds>,
    cancel: Option<&'a AtomicBool>,
    /// The side the search plays for (the bot).
    root: cc::Color,
    nodes: u64,
    stopped: bool,
    /// Past depth 1 the deadline may stop the search.
    may_stop: bool,
}

impl Search<'_> {
    /// The value of playing `m` on `board` for the side to move. A capture
    /// that may fail is a chance node (plan bot D5): both outcomes searched
    /// with the full window, weighed by the **Duel odds**.
    fn move_value(
        &mut self,
        board: &cc::Board,
        m: cc::Move,
        depth: u8,
        alpha: i32,
        beta: i32,
        ply: i32,
    ) -> i32 {
        let mut after = board.clone();
        after.play_unchecked(m);
        let p = self.capture_odds(board, m);
        if p >= 1.0 {
            return -self.negamax(&after, depth - 1, -beta, -alpha, ply + 1);
        }
        let won = -self.negamax(&after, depth - 1, -INF, INF, ply + 1);
        let lost = match failed_capture_board(board, m) {
            Some(b) => -self.negamax(&b, depth - 1, -INF, INF, ply + 1),
            None => -(MATE - ply - 1),
        };
        (p * f64::from(won) + (1.0 - p) * f64::from(lost)).round() as i32
    }

    /// The chance `m` stands: 1 for a quiet move or without odds.
    fn capture_odds(&self, board: &cc::Board, m: cc::Move) -> f64 {
        let Some(odds) = self.odds else { return 1.0 };
        let side = board.side_to_move();
        let Some(attacker) = board.piece_on(m.from) else {
            return 1.0;
        };
        let defender = if board.colors(!side).has(m.to) {
            board.piece_on(m.to)
        } else if attacker == cc::Piece::Pawn && m.from.file() != m.to.file() {
            Some(cc::Piece::Pawn) // en passant
        } else {
            None
        };
        match defender {
            Some(d) => odds(kind(attacker), kind(d), side == self.root),
            None => 1.0,
        }
    }

    fn negamax(
        &mut self,
        board: &cc::Board,
        depth: u8,
        mut alpha: i32,
        beta: i32,
        ply: i32,
    ) -> i32 {
        self.nodes += 1;
        if self.may_stop && self.nodes.is_multiple_of(1024) {
            let late = self.deadline.is_some_and(|d| Instant::now() >= d);
            let cancelled = self.cancel.is_some_and(|c| c.load(Ordering::Relaxed));
            if late || cancelled {
                self.stopped = true;
            }
        }
        if self.stopped {
            return 0;
        }
        let moves = ordered(board);
        if moves.is_empty() {
            return if board.checkers().is_empty() {
                0
            } else {
                -(MATE - ply)
            };
        }
        if depth == 0 {
            return eval(board);
        }
        let mut best = -INF;
        for m in moves {
            let v = self.move_value(board, m, depth, alpha, beta, ply);
            best = best.max(v);
            alpha = alpha.max(v);
            if alpha >= beta {
                break;
            }
        }
        best
    }
}

/// Legal moves, captures first (most valuable victim, least valuable
/// attacker), then promotions, then the rest.
fn ordered(board: &cc::Board) -> Vec<cc::Move> {
    let mut moves = Vec::new();
    board.generate_moves(|ms| {
        moves.extend(ms);
        false
    });
    let them = board.colors(!board.side_to_move());
    let key = |m: &cc::Move| -> i32 {
        let attacker = board.piece_on(m.from).map_or(0, value);
        if them.has(m.to) {
            let victim = board.piece_on(m.to).map_or(0, value);
            -(10 * victim - attacker) - 10_000
        } else if m.promotion.is_some() {
            -5_000
        } else {
            0
        }
    };
    moves.sort_by_key(key);
    moves
}

fn kind(p: cc::Piece) -> PieceKind {
    match p {
        cc::Piece::Pawn => PieceKind::Pawn,
        cc::Piece::Knight => PieceKind::Knight,
        cc::Piece::Bishop => PieceKind::Bishop,
        cc::Piece::Rook => PieceKind::Rook,
        cc::Piece::Queen => PieceKind::Queen,
        cc::Piece::King => PieceKind::King,
    }
}

fn value(p: cc::Piece) -> i32 {
    match p {
        cc::Piece::Pawn => 100,
        cc::Piece::Knight => 320,
        cc::Piece::Bishop => 330,
        cc::Piece::Rook => 500,
        cc::Piece::Queen => 900,
        cc::Piece::King => 0,
    }
}

/// Piece-square tables (the "simplified evaluation function"), White's
/// view, a8 first.
#[rustfmt::skip]
const PST: [[i32; 64]; 6] = [
    [0,0,0,0,0,0,0,0, 50,50,50,50,50,50,50,50, 10,10,20,30,30,20,10,10, 5,5,10,25,25,10,5,5,
     0,0,0,20,20,0,0,0, 5,-5,-10,0,0,-10,-5,5, 5,10,10,-20,-20,10,10,5, 0,0,0,0,0,0,0,0],
    [-50,-40,-30,-30,-30,-30,-40,-50, -40,-20,0,0,0,0,-20,-40, -30,0,10,15,15,10,0,-30, -30,5,15,20,20,15,5,-30,
     -30,0,15,20,20,15,0,-30, -30,5,10,15,15,10,5,-30, -40,-20,0,5,5,0,-20,-40, -50,-40,-30,-30,-30,-30,-40,-50],
    [-20,-10,-10,-10,-10,-10,-10,-20, -10,0,0,0,0,0,0,-10, -10,0,5,10,10,5,0,-10, -10,5,5,10,10,5,5,-10,
     -10,0,10,10,10,10,0,-10, -10,10,10,10,10,10,10,-10, -10,5,0,0,0,0,5,-10, -20,-10,-10,-10,-10,-10,-10,-20],
    [0,0,0,0,0,0,0,0, 5,10,10,10,10,10,10,5, -5,0,0,0,0,0,0,-5, -5,0,0,0,0,0,0,-5,
     -5,0,0,0,0,0,0,-5, -5,0,0,0,0,0,0,-5, -5,0,0,0,0,0,0,-5, 0,0,0,5,5,0,0,0],
    [-20,-10,-10,-5,-5,-10,-10,-20, -10,0,0,0,0,0,0,-10, -10,0,5,5,5,5,0,-10, -5,0,5,5,5,5,0,-5,
     0,0,5,5,5,5,0,-5, -10,5,5,5,5,5,0,-10, -10,0,5,0,0,0,0,-10, -20,-10,-10,-5,-5,-10,-10,-20],
    [-30,-40,-40,-50,-50,-40,-40,-30, -30,-40,-40,-50,-50,-40,-40,-30, -30,-40,-40,-50,-50,-40,-40,-30, -30,-40,-40,-50,-50,-40,-40,-30,
     -20,-30,-30,-40,-40,-30,-30,-20, -10,-20,-20,-20,-20,-20,-20,-10, 20,20,0,0,0,0,20,20, 20,30,10,0,0,10,30,20],
];

/// Material and placement, from the side to move's view.
fn eval(board: &cc::Board) -> i32 {
    let mut score = 0;
    for sq in board.occupied() {
        let (Some(piece), Some(color)) = (board.piece_on(sq), board.color_on(sq)) else {
            continue;
        };
        let (file, rank) = (sq.file() as usize, sq.rank() as usize);
        let index = match color {
            cc::Color::White => (7 - rank) * 8 + file,
            cc::Color::Black => rank * 8 + file,
        };
        let v = value(piece) + PST[piece as usize][index];
        score += if color == cc::Color::White { v } else { -v };
    }
    if board.side_to_move() == cc::Color::White {
        score
    } else {
        -score
    }
}

/// The bot's copy of the match's game (plan bot D14): the `MatchState`s and
/// `DuelEnded`s a player gets, replayed through the rules, so castling and
/// en passant rights (not in a `Board`) are known.
pub struct Mirror {
    game: ChessGame,
    /// The last duel's winner, waiting for its capture to show up.
    duel: Option<DuelWinner>,
}

impl Default for Mirror {
    fn default() -> Self {
        Self::new()
    }
}

impl Mirror {
    pub fn new() -> Self {
        Self {
            game: ChessGame::new(),
            duel: None,
        }
    }

    pub fn game(&self) -> &ChessGame {
        &self.game
    }

    /// A duel ended: its capture is applied by the next state.
    pub fn duel_ended(&mut self, winner: DuelRole) {
        self.duel = Some(match winner {
            DuelRole::Attacker => DuelWinner::Attacker,
            DuelRole::Defender => DuelWinner::Defender,
        });
    }

    /// A chess-phase state: play its last move if it is new; resync from the
    /// board (without castling or en passant rights) if replaying disagrees.
    pub fn state(&mut self, board: &Board, side_to_move: Color, last_move: Option<ChessMove>) {
        if self.in_step(board, side_to_move) {
            self.duel = None;
            return;
        }
        if let Some(mv) = last_move {
            let duel = match self.game.check_move(&mv) {
                Ok(MoveKind::Capture { .. }) => self.duel.take(),
                _ => None,
            };
            let _ = self.game.play(&mv, duel);
        }
        self.duel = None;
        if !self.in_step(board, side_to_move) {
            tracing::warn!("bot mirror out of step; rebuilt from the board");
            if let Some(game) = ChessGame::from_position(board, side_to_move) {
                self.game = game;
            }
        }
    }

    fn in_step(&self, board: &Board, side_to_move: Color) -> bool {
        self.game.board() == *board && self.game.side_to_move() == side_to_move
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::chess::{PieceKind, Square};

    fn sq(name: &str) -> Square {
        let b = name.as_bytes();
        Square::new(b[0] - b'a', b[1] - b'1').expect("square")
    }

    fn mv(uci: &str) -> ChessMove {
        ChessMove {
            from: sq(&uci[0..2]),
            to: sq(&uci[2..4]),
            promotion: uci.chars().nth(4).map(|_| PieceKind::Queen),
        }
    }

    // C10: castling, an en passant capture and a failed rook capture from
    // its home square, replayed from what a player is told.
    #[test]
    fn the_mirror_follows_a_game_with_special_moves_and_a_failed_capture() {
        use DuelWinner::*;
        let line: [(&str, Option<DuelWinner>); 15] = [
            ("h2h4", None),
            ("g7g5", None),
            ("h4g5", Some(Attacker)),
            ("f7f5", None),
            ("g5f6", Some(Attacker)), // en passant
            ("g8h6", None),
            ("h1h6", Some(Defender)), // the rook fails: no more short castling
            ("f8g7", None),
            ("g1f3", None),
            ("e8g8", None), // black castles
            ("e2e3", None),
            ("a7a6", None),
            ("f1e2", None),
            ("a6a5", None),
            ("b1c3", None),
        ];
        let mut reference = ChessGame::new();
        let mut mirror = Mirror::new();
        for (uci, duel) in line {
            reference.play(&mv(uci), duel).expect("a legal line");
            if let Some(w) = duel {
                mirror.duel_ended(match w {
                    Attacker => DuelRole::Attacker,
                    Defender => DuelRole::Defender,
                });
            }
            let (board, side, last) = (
                reference.board(),
                reference.side_to_move(),
                reference.last_move(),
            );
            mirror.state(&board, side, last);
            // A resent state (a draw offer, a rejoin) changes nothing.
            mirror.state(&board, side, last);
            assert_eq!(mirror.game().board(), board, "after {uci}");
            assert_eq!(
                mirror.game().legal_moves(),
                reference.legal_moves(),
                "after {uci}"
            );
        }
        // After 13 ... a5 white could castle short (f1, g1 empty) but for the failed rook.
        let mut white = ChessGame::new();
        for (uci, duel) in line.iter().take(14) {
            white.play(&mv(uci), *duel).unwrap();
        }
        assert!(!white.legal_moves().contains(&mv("e1g1")));
    }

    #[test]
    fn a_state_it_cannot_reach_resyncs_the_mirror() {
        let target = ChessGame::from_fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1");
        let mut mirror = Mirror::new();
        mirror.state(&target.board(), Color::White, Some(mv("e7e5")));
        assert_eq!(mirror.game().board(), target.board());
        assert_eq!(mirror.game().legal_moves(), target.legal_moves());
    }

    // ---- the search (plan bot C1, C2, C6-C9) ------------------------------

    use crate::game::bot::difficulty;
    use rand::{rngs::StdRng, SeedableRng};
    use shared::protocol::Difficulty;
    use std::time::{Duration, Instant};

    /// `level`'s move at its own depth, no deadline, certain captures.
    fn pick(fen: &str, level: Difficulty, seed: u64) -> ChessMove {
        let game = ChessGame::from_fen(fen);
        let l = difficulty::chess(level);
        let think = Think {
            depth: l.depth,
            noise_cp: l.noise_cp,
            deadline: None,
            odds: None,
            cancel: None,
        };
        choose(&game, &think, &mut StdRng::seed_from_u64(seed)).expect("a move")
    }

    // C1
    #[test]
    fn every_level_mates_in_one() {
        for level in [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
            for seed in 0..5 {
                assert_eq!(
                    pick("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", level, seed),
                    mv("a1a8"),
                    "{level:?}"
                );
            }
        }
    }

    // C2
    #[test]
    fn normal_takes_a_hanging_queen() {
        assert_eq!(
            pick("4k3/8/8/3q4/4P3/8/8/4K3 w - - 0 1", Difficulty::Normal, 1),
            mv("e4d5")
        );
    }

    // C6: an exposed king is taken without a search.
    #[test]
    fn an_exposed_king_is_taken() {
        let mut game = ChessGame::from_fen("4r2k/8/8/8/4R3/8/8/4K3 w - - 0 1");
        game.play(&mv("e4e8"), Some(DuelWinner::Defender)).unwrap();
        let think = Think {
            depth: 5,
            noise_cp: 0,
            deadline: None,
            odds: None,
            cancel: None,
        };
        let got = choose(&game, &think, &mut StdRng::seed_from_u64(0));
        assert_eq!(got, Some(mv("e8e1")));
    }

    // C7
    #[test]
    fn easy_varies_its_opening_and_hard_does_not() {
        let opening = |level: Difficulty| {
            let mut seen = std::collections::HashSet::new();
            for seed in 0..20 {
                let l = difficulty::chess(level);
                let think = Think {
                    depth: 2,
                    noise_cp: l.noise_cp,
                    deadline: None,
                    odds: None,
                    cancel: None,
                };
                let game = ChessGame::new();
                seen.insert(choose(&game, &think, &mut StdRng::seed_from_u64(seed)).unwrap());
            }
            seen.len()
        };
        assert!(opening(Difficulty::Easy) >= 3);
        assert_eq!(opening(Difficulty::Hard), 1);
    }

    // C8
    #[test]
    fn the_think_budget_follows_the_clock() {
        let ms = Duration::from_millis;
        let s = Duration::from_secs;
        assert_eq!(think_budget(Difficulty::Hard, s(10), s(0)), ms(333));
        assert_eq!(think_budget(Difficulty::Hard, s(600), s(5)), s(3));
        assert_eq!(think_budget(Difficulty::Easy, s(1), s(0)), ms(50));
        assert_eq!(think_budget(Difficulty::Normal, s(60), s(2)), s(1));
    }

    // C9
    #[test]
    fn the_search_stops_at_its_deadline() {
        let think = Think {
            depth: 5,
            noise_cp: 0,
            deadline: Some(Instant::now() + Duration::from_millis(50)),
            odds: None,
            cancel: None,
        };
        let start = Instant::now();
        let game = ChessGame::new();
        let got = choose(&game, &think, &mut StdRng::seed_from_u64(0)).unwrap();
        assert!(
            start.elapsed() < Duration::from_millis(200),
            "{:?}",
            start.elapsed()
        );
        assert!(game.legal_moves().contains(&got));
    }

    // A cancelled search stops after depth 1 (an aborted search frees its thread).
    #[test]
    fn a_cancelled_search_stops_early() {
        let cancel = AtomicBool::new(true);
        let think = Think {
            depth: 12,
            noise_cp: 0,
            deadline: None,
            odds: None,
            cancel: Some(&cancel),
        };
        let start = Instant::now();
        let got = choose(&ChessGame::new(), &think, &mut StdRng::seed_from_u64(0)).unwrap();
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "{:?}",
            start.elapsed()
        );
        assert!(ChessGame::new().legal_moves().contains(&got));
    }

    // ---- duel odds (plan bot C3-C5c) --------------------------------------

    /// Certain captures, depth 1, no noise: the baseline the odds change.
    fn certain(fen: &str) -> ChessMove {
        let game = ChessGame::from_fen(fen);
        let think = Think {
            depth: 1,
            noise_cp: 0,
            deadline: None,
            odds: None,
            cancel: None,
        };
        choose(&game, &think, &mut StdRng::seed_from_u64(0)).expect("a move")
    }

    fn hard_with_odds(fen: &str) -> ChessMove {
        let game = ChessGame::from_fen(fen);
        let odds = |a, d, attacks| duel_odds(a, d, attacks, None);
        let think = Think {
            depth: difficulty::chess(Difficulty::Hard).depth,
            noise_cp: 0,
            deadline: None,
            odds: Some(&odds),
            cancel: None,
        };
        choose(&game, &think, &mut StdRng::seed_from_u64(0)).expect("a move")
    }

    // C3
    #[test]
    fn duel_odds_turn_a_free_pawn_into_a_bad_trade_for_the_queen() {
        let fen = "7k/8/8/3p4/8/8/8/K2Q4 w - - 0 1";
        assert_eq!(certain(fen), mv("d1d5"));
        assert_ne!(hard_with_odds(fen), mv("d1d5"));
    }

    // C4
    #[test]
    fn duel_odds_follow_the_tier_gap_and_the_matchs_duels() {
        use PieceKind::*;
        let close = |a: f64, b: f64| (a - b).abs() < 1e-3;
        assert!(close(duel_odds(Pawn, Queen, true, None), 0.2));
        assert!(close(duel_odds(Queen, Pawn, true, None), 0.8));
        assert!(close(duel_odds(Rook, Rook, true, None), 0.5));
        assert!(close(duel_odds(Knight, Bishop, true, None), 0.5));
        let won3 = Some(DuelTally { won: 3, lost: 0 });
        assert!(close(duel_odds(Rook, Rook, true, won3), 5.0 / 7.0));
        assert!(close(duel_odds(Rook, Rook, false, won3), 1.0 - 5.0 / 7.0));
        // Clamped to [0.15, 0.85].
        assert!(close(duel_odds(Queen, Pawn, true, won3), 0.85));
    }

    // C5: failing with a pinned rook exposes the king: a loss.
    #[test]
    fn a_capture_whose_failure_exposes_the_king_is_avoided() {
        let fen = "4r2k/8/8/8/4R3/8/8/4K3 w - - 0 1";
        assert_eq!(certain(fen), mv("e4e8"));
        assert_ne!(hard_with_odds(fen), mv("e4e8"));
    }

    // C5b: a king that loses its duel loses the game.
    #[test]
    fn a_king_capture_that_may_fail_is_avoided() {
        let fen = "4k3/8/8/8/8/8/4p3/4K3 w - - 0 1";
        assert_eq!(certain(fen), mv("e1e2"));
        assert_ne!(hard_with_odds(fen), mv("e1e2"));
    }

    // C5c: the search's failed capture is the rules' own.
    #[test]
    fn failed_capture_board_agrees_with_the_rules() {
        use crate::rules::failed_capture_board;
        let engine = |fen: &str| cc::Board::from_fen(fen, false).unwrap();
        let cases = [
            ("4k3/8/8/8/8/8/7p/R3K2R w KQ - 0 1", "h1h2", true),
            ("4k3/8/8/8/8/8/4p3/4K3 w - - 0 1", "e1e2", false),
            ("4r2k/8/8/8/4R3/8/8/4K3 w - - 0 1", "e4e8", false),
        ];
        for (fen, uci, survives) in cases {
            let board = engine(fen);
            let m: cc::Move = uci.parse().unwrap();
            let after = failed_capture_board(&board, m);
            let mut game = ChessGame::from_fen(fen);
            game.play(&mv(uci), Some(DuelWinner::Defender)).unwrap();
            assert_eq!(after.is_some(), survives, "{uci}");
            match after {
                Some(b) => {
                    assert_eq!(game.engine_board(), Some(&b), "{uci}");
                    // White keeps only the long castle.
                    assert_eq!(b.castle_rights(cc::Color::White).short, None);
                    assert_eq!(b.castle_rights(cc::Color::White).long, Some(cc::File::A));
                }
                // A lost game, or an exposed king for the other side to take.
                None => assert!(
                    game.result().is_some() || game.engine_board().is_none(),
                    "{uci}"
                ),
            }
        }
    }
}
