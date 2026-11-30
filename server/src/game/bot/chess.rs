//! The bot's chess (plan bot D4, D5, D14): its own copy of the game, fed
//! from what a player is told, and the search that picks its moves.

use shared::{
    chess::{Board, ChessMove, Color},
    protocol::DuelRole,
};

use crate::rules::{ChessGame, DuelWinner, MoveKind};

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
}
