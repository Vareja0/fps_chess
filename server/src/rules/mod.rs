//! Chess rules for the server, wrapping `cozy-chess` (ADR-0005), plus our
//! additions: every capture is a duel, failed captures, exposed kings.
//! Rules: docs/game-design.md; plan: docs/plans/chess-rules.md.

use cozy_chess as cc;
use shared::chess::{
    Board, ChessMove, Color, DuelMark, GameResult, ListedMove, Piece, PieceKind, ResultReason,
    Square,
};

/// What a legal move is, decided before it is played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveKind {
    /// No capture (includes castling and non-capturing promotion).
    Quiet,
    /// Takes an enemy piece (includes en passant). Needs a duel first.
    /// `attacker` is the piece as it stands before moving: a pawn making a
    /// promoting capture is a pawn, and promotes only if it wins.
    Capture { attacker: Piece, defender: Piece },
    /// Takes an exposed king: no duel, wins the game.
    KingCapture,
}

/// Who won the duel that decides a capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuelWinner {
    Attacker,
    Defender,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveError {
    /// The game already has a result.
    GameOver,
    /// Not one of `legal_moves()`.
    Illegal,
    /// A capture was played without the duel's winner.
    DuelResultMissing,
    /// A duel winner was given for a move that needs no duel.
    UnexpectedDuelResult,
}

#[derive(Clone)]
enum Position {
    Normal(cc::Board),
    /// After a failed capture left the attacker's king attacked: the side to
    /// move may only take that king. No engine board can hold this.
    Exposed {
        pieces: cc::BoardBuilder,
        king: cc::Square,
        attackers: Vec<cc::Square>,
    },
    /// No king on one side, so no engine board: the game is over.
    Finished {
        pieces: Board,
        side_to_move: Color,
    },
}

impl Default for ChessGame {
    fn default() -> Self {
        Self::new()
    }
}

/// One chess game, from the standard start to its result.
#[derive(Clone)]
pub struct ChessGame {
    position: Position,
    /// Positions since the last capture, pawn move or duel; the current
    /// position is the last entry. Used for threefold repetition.
    history: Vec<cc::Board>,
    result: Option<GameResult>,
    /// The last move applied to the board (a failed capture: the attempt).
    last_move: Option<ChessMove>,
    /// The **Move list** (plan move-list D1): every move played, in order.
    moves: Vec<ListedMove>,
}

impl ChessGame {
    /// Standard starting position, white to move.
    pub fn new() -> Self {
        Self::from_board(cc::Board::default())
    }

    /// Game from a FEN string (tests only). Panics on invalid FEN.
    #[cfg(test)]
    pub fn from_fen(fen: &str) -> Self {
        Self::from_board(cc::Board::from_fen(fen, false).expect("valid FEN"))
    }

    /// A game at this placement with `side_to_move` to move, no castling or
    /// en passant rights and no history (plan bot D14: the bot's resync);
    /// `None` if that is no legal position.
    pub(crate) fn from_position(board: &Board, side_to_move: Color) -> Option<Self> {
        let mut b = cc::BoardBuilder::empty();
        for (sq, piece) in board.pieces() {
            *b.square_mut(square_to(sq)) = Some((kind_to(piece.kind), color_to(piece.color)));
        }
        b.side_to_move = color_to(side_to_move);
        b.build().ok().map(Self::from_board)
    }

    fn from_board(board: cc::Board) -> Self {
        let mut game = Self {
            history: vec![board.clone()],
            position: Position::Normal(board),
            result: None,
            last_move: None,
            moves: Vec::new(),
        };
        game.evaluate();
        game
    }

    pub fn side_to_move(&self) -> Color {
        match &self.position {
            Position::Normal(b) => color_from(b.side_to_move()),
            Position::Exposed { pieces, .. } => color_from(pieces.side_to_move),
            Position::Finished { side_to_move, .. } => *side_to_move,
        }
    }

    /// Current piece placement.
    pub fn board(&self) -> Board {
        match &self.position {
            Position::Normal(b) => pieces_of(&cc::BoardBuilder::from_board(b)),
            Position::Exposed { pieces, .. } => pieces_of(pieces),
            Position::Finished { pieces, .. } => pieces.clone(),
        }
    }

    /// Every legal move for the side to move; empty once the game is over.
    pub fn legal_moves(&self) -> Vec<ChessMove> {
        match &self.position {
            Position::Exposed {
                king, attackers, ..
            } => attackers
                .iter()
                .map(|from| ChessMove {
                    from: square_from(*from),
                    to: square_from(*king),
                    promotion: None,
                })
                .collect(),
            _ => self.legal().into_iter().map(|(m, _)| m).collect(),
        }
    }

    /// Classify a move without playing it.
    pub fn check_move(&self, mv: &ChessMove) -> Result<MoveKind, MoveError> {
        self.resolve(mv).map(|(kind, _)| kind)
    }

    /// Play a move; captures need the duel's winner. On error nothing changes.
    pub fn play(&mut self, mv: &ChessMove, duel: Option<DuelWinner>) -> Result<(), MoveError> {
        let (kind, engine_move) = self.resolve(mv)?;
        // From the position before the move (plan move-list D2a).
        let san = self.san(mv, engine_move);
        match (kind, duel, engine_move) {
            (MoveKind::KingCapture, None, _) => self.capture_king(mv),
            (MoveKind::Quiet, None, Some(m))
            | (MoveKind::Capture { .. }, Some(DuelWinner::Attacker), Some(m)) => {
                if let Position::Normal(board) = &mut self.position {
                    board.play(m);
                }
                self.record();
                self.evaluate();
            }
            (MoveKind::Capture { .. }, Some(DuelWinner::Defender), Some(m)) => {
                let Position::Normal(board) = &self.position else {
                    unreachable!("captures exist only in a normal position");
                };
                let (position, result) = failed_capture(board, m);
                self.position = position;
                self.result = result;
                self.record();
                self.evaluate();
            }
            (MoveKind::Capture { .. }, None, _) => return Err(MoveError::DuelResultMissing),
            _ => return Err(MoveError::UnexpectedDuelResult),
        }
        self.last_move = Some(*mv);
        let san = san + self.check_suffix();
        self.moves.push(ListedMove {
            san,
            duel: duel.map(|d| match d {
                DuelWinner::Attacker => DuelMark::Won,
                DuelWinner::Defender => DuelMark::Lost,
            }),
        });
        Ok(())
    }

    /// `#`, `+` or nothing, from the position a move left (plan move-list D3).
    fn check_suffix(&self) -> &'static str {
        match (&self.position, self.result.map(|r| r.reason)) {
            (_, Some(ResultReason::Checkmate | ResultReason::KingCapture)) => "#",
            (Position::Normal(board), _) if !board.checkers().is_empty() => "+",
            (Position::Exposed { .. }, _) => "+",
            _ => "",
        }
    }

    /// The **Move list** so far.
    pub fn moves(&self) -> &[ListedMove] {
        &self.moves
    }

    /// `mv` in short algebraic notation, before it is played, without the
    /// check suffix (plan move-list D2, D5).
    fn san(&self, mv: &ChessMove, engine_move: Option<cc::Move>) -> String {
        match (&self.position, engine_move) {
            (Position::Normal(board), Some(m)) => move_san(board, m),
            (
                Position::Exposed {
                    pieces, attackers, ..
                },
                _,
            ) => {
                let from = square_to(mv.from);
                let (piece, _) = pieces
                    .square(from)
                    .expect("a king capture starts on a piece");
                let rivals = attackers
                    .iter()
                    .copied()
                    .filter(|sq| *sq != from && pieces.square(*sq).map(|(p, _)| p) == Some(piece));
                capture_san(piece, from, square_to(mv.to), None, rivals)
            }
            _ => unreachable!("a resolved move is a normal move or a king capture"),
        }
    }

    /// Classify a move and find its engine form (none for a king capture).
    /// Errors in precedence order: game over, then illegal.
    fn resolve(&self, mv: &ChessMove) -> Result<(MoveKind, Option<cc::Move>), MoveError> {
        if self.result.is_some() {
            return Err(MoveError::GameOver);
        }
        match &self.position {
            Position::Exposed { .. } if self.legal_moves().contains(mv) => {
                Ok((MoveKind::KingCapture, None))
            }
            Position::Exposed { .. } => Err(MoveError::Illegal),
            Position::Normal(board) => {
                let m = self.find(mv)?;
                Ok((classify(board, m), Some(m)))
            }
            Position::Finished { .. } => Err(MoveError::GameOver),
        }
    }

    /// Take the exposed king with `mv` (already checked legal): game over.
    fn capture_king(&mut self, mv: &ChessMove) {
        let Position::Exposed { pieces, king, .. } = &self.position else {
            unreachable!("king captures exist only in the exposed state");
        };
        let mut b = pieces.clone();
        let from = square_to(mv.from);
        let capturer = b.square(from);
        *b.square_mut(from) = None;
        *b.square_mut(*king) = capturer;
        let winner = color_from(b.side_to_move);
        self.position = Position::Finished {
            pieces: pieces_of(&b),
            side_to_move: color_from(!b.side_to_move),
        };
        self.result = Some(GameResult {
            winner: Some(winner),
            reason: ResultReason::KingCapture,
        });
    }

    /// The side to move, if it is in check on the current board (checkmate
    /// included). `None` for exposed-king and finished positions.
    pub fn in_check(&self) -> Option<Color> {
        match &self.position {
            Position::Normal(board) if !board.checkers().is_empty() => {
                Some(color_from(board.side_to_move()))
            }
            _ => None,
        }
    }

    /// The engine board of a normal position, for the bot's search (plan
    /// bot D14); `None` with an exposed king or once the game is over.
    pub(crate) fn engine_board(&self) -> Option<&cc::Board> {
        match &self.position {
            Position::Normal(b) if self.result.is_none() => Some(b),
            _ => None,
        }
    }

    /// The last move applied to the board.
    pub fn last_move(&self) -> Option<ChessMove> {
        self.last_move
    }

    pub fn result(&self) -> Option<GameResult> {
        self.result
    }

    /// Add the current position to the repetition history, restarting it
    /// after anything irreversible. A capture, a pawn move and every duel
    /// (failed captures set it explicitly) leave the halfmove clock at 0,
    /// so the clock is the signal (plan D4).
    fn record(&mut self) {
        if let Position::Normal(board) = &self.position {
            if board.halfmove_clock() == 0 {
                self.history.clear();
            }
            self.history.push(board.clone());
        }
    }

    /// Decide the result, if any, in priority order (plan D12).
    fn evaluate(&mut self) {
        let Position::Normal(board) = &self.position else {
            return;
        };
        let side = board.side_to_move();
        let has_moves = board.generate_moves(|_| true);
        let reason = if !has_moves && !board.checkers().is_empty() {
            self.result = Some(GameResult {
                winner: Some(color_from(!side)),
                reason: ResultReason::Checkmate,
            });
            return;
        } else if !has_moves {
            ResultReason::Stalemate
        } else if board.occupied().len() == 2 {
            ResultReason::BareKings
        } else if self
            .history
            .iter()
            .filter(|b| b.same_position(board))
            .count()
            >= 3
        {
            ResultReason::ThreefoldRepetition
        } else if board.halfmove_clock() >= 100 {
            ResultReason::FiftyMoveRule
        } else {
            return;
        };
        self.result = Some(GameResult {
            winner: None,
            reason,
        });
    }

    fn find(&self, mv: &ChessMove) -> Result<cc::Move, MoveError> {
        self.legal()
            .into_iter()
            .find(|(m, _)| m == mv)
            .map(|(_, e)| e)
            .ok_or(MoveError::Illegal)
    }

    /// Legal moves paired with their engine form.
    fn legal(&self) -> Vec<(ChessMove, cc::Move)> {
        let Position::Normal(board) = &self.position else {
            return Vec::new();
        };
        if self.result.is_some() {
            return Vec::new();
        }
        let mut out = Vec::new();
        board.generate_moves(|moves| {
            for m in moves {
                out.push((external(board, m), m));
            }
            false
        });
        out
    }
}

/// Is this legal engine move a capture, and of what?
fn classify(board: &cc::Board, m: cc::Move) -> MoveKind {
    let side = board.side_to_move();
    let attacker = piece_at(board, m.from).expect("a legal move starts on a piece");
    if let Some(defender) = board
        .color_on(m.to)
        .filter(|c| *c != side)
        .and_then(|_| piece_at(board, m.to))
    {
        return MoveKind::Capture { attacker, defender };
    }
    // En passant: a pawn moving diagonally onto an empty square.
    if attacker.kind == PieceKind::Pawn && m.from.file() != m.to.file() {
        let passed = cc::Square::new(m.to.file(), m.from.rank());
        let defender = piece_at(board, passed).expect("en passant takes a pawn");
        return MoveKind::Capture { attacker, defender };
    }
    MoveKind::Quiet
}

/// The board after the attacker of `m` lost its duel: the attacking piece is
/// removed, the defender stays, and the turn passes.
fn failed_capture(board: &cc::Board, m: cc::Move) -> (Position, Option<GameResult>) {
    match after_failure(board, m) {
        Failure::KingLost { pieces, winner } => {
            let winner = color_from(winner);
            let finished = Position::Finished {
                pieces: pieces_of(&pieces),
                side_to_move: winner,
            };
            let result = GameResult {
                winner: Some(winner),
                reason: ResultReason::KingLostDuel,
            };
            (finished, Some(result))
        }
        Failure::Exposed {
            pieces,
            king,
            attackers,
        } => (
            Position::Exposed {
                pieces,
                king,
                attackers,
            },
            None,
        ),
        Failure::Board(board) => (Position::Normal(board), None),
    }
}

/// The engine board after `m`'s attacker lost its duel (plan bot D5: the
/// search's failed capture), or `None` when that loses the attacker the
/// game: its king lost the duel, or its king is left for the taking.
pub(crate) fn failed_capture_board(board: &cc::Board, m: cc::Move) -> Option<cc::Board> {
    match after_failure(board, m) {
        Failure::Board(board) => Some(board),
        Failure::KingLost { .. } | Failure::Exposed { .. } => None,
    }
}

/// What a failed capture leaves.
enum Failure {
    /// The attacker was the king: the other side wins.
    KingLost {
        pieces: cc::BoardBuilder,
        winner: cc::Color,
    },
    /// The attacker's king is attacked; the side to move may only take it.
    Exposed {
        pieces: cc::BoardBuilder,
        king: cc::Square,
        attackers: Vec<cc::Square>,
    },
    Board(cc::Board),
}

/// The attacking piece removed, the defender stays, the turn passes; the
/// one copy of these rules for the game and the bot's search.
fn after_failure(board: &cc::Board, m: cc::Move) -> Failure {
    let attacker_side = board.side_to_move();
    let attacker = board.piece_on(m.from);
    let mut b = cc::BoardBuilder::from_board(board);
    *b.square_mut(m.from) = None;
    b.side_to_move = !attacker_side;
    if attacker == Some(cc::Piece::King) {
        return Failure::KingLost {
            pieces: b,
            winner: !attacker_side,
        };
    }
    b.en_passant = None;
    b.halfmove_clock = 0;
    if attacker_side == cc::Color::Black {
        b.fullmove_number += 1;
    }
    let back_rank = match attacker_side {
        cc::Color::White => cc::Rank::First,
        cc::Color::Black => cc::Rank::Eighth,
    };
    if attacker == Some(cc::Piece::Rook) && m.from.rank() == back_rank {
        let rights = b.castle_rights_mut(attacker_side);
        if rights.short == Some(m.from.file()) {
            rights.short = None;
        }
        if rights.long == Some(m.from.file()) {
            rights.long = None;
        }
    }
    let attacker_king = find_king(&b, attacker_side);
    let attackers = attackers_of(&b, attacker_king, !attacker_side);
    if !attackers.is_empty() {
        return Failure::Exposed {
            pieces: b,
            king: attacker_king,
            attackers,
        };
    }
    Failure::Board(b.build().expect("a failed capture leaves a valid board"))
}

fn find_king(b: &cc::BoardBuilder, color: cc::Color) -> cc::Square {
    cc::Square::ALL
        .into_iter()
        .find(|sq| b.square(*sq) == Some((cc::Piece::King, color)))
        .expect("the side that just moved still has its king")
}

/// Squares of `by`'s pieces attacking `target`, using cozy's attack tables.
/// No king branch: kings never stand next to each other.
fn attackers_of(b: &cc::BoardBuilder, target: cc::Square, by: cc::Color) -> Vec<cc::Square> {
    // Occupancy first: the sliding-piece attack sets depend on it.
    let mut occupied = cc::BitBoard::EMPTY;
    for sq in cc::Square::ALL {
        if b.square(sq).is_some() {
            occupied |= sq.bitboard();
        }
    }
    let diagonal = cc::get_bishop_moves(target, occupied);
    let straight = cc::get_rook_moves(target, occupied);
    let pawn = cc::get_pawn_attacks(target, !by);
    let knight = cc::get_knight_moves(target);
    cc::Square::ALL
        .into_iter()
        .filter(|sq| {
            let Some((piece, color)) = b.square(*sq) else {
                return false;
            };
            color == by
                && match piece {
                    cc::Piece::Pawn => pawn.has(*sq),
                    cc::Piece::Knight => knight.has(*sq),
                    cc::Piece::Bishop => diagonal.has(*sq),
                    cc::Piece::Rook => straight.has(*sq),
                    cc::Piece::Queen => diagonal.has(*sq) || straight.has(*sq),
                    cc::Piece::King => false,
                }
        })
        .collect()
}

/// A legal engine move in short algebraic notation, without the check
/// suffix (plan move-list D2).
fn move_san(board: &cc::Board, m: cc::Move) -> String {
    let piece = board
        .piece_on(m.from)
        .expect("a legal move starts on a piece");
    if piece == cc::Piece::King && board.color_on(m.to) == Some(board.side_to_move()) {
        return if m.to.file() > m.from.file() {
            "O-O"
        } else {
            "O-O-O"
        }
        .into();
    }
    let mut rivals = Vec::new();
    board.generate_moves(|moves| {
        rivals.extend(
            moves
                .into_iter()
                .filter(|o| o.to == m.to && o.from != m.from && moves.piece == piece)
                .map(|o| o.from),
        );
        false
    });
    let to = square_from(m.to);
    let promotion = m.promotion.map(kind_from);
    if matches!(classify(board, m), MoveKind::Capture { .. }) {
        return capture_san(piece, m.from, m.to, promotion, rivals.into_iter());
    }
    let mut out = String::new();
    if piece != cc::Piece::Pawn {
        out.push(letter(piece));
        out.push_str(&disambiguation(m.from, rivals.into_iter()));
    }
    push_square(&mut out, to);
    push_promotion(&mut out, promotion);
    out
}

/// A capture by `piece` from `from` on `to`; `rivals` are the other
/// squares a piece of the same kind could take from.
fn capture_san(
    piece: cc::Piece,
    from: cc::Square,
    to: cc::Square,
    promotion: Option<PieceKind>,
    rivals: impl Iterator<Item = cc::Square>,
) -> String {
    let mut out = String::new();
    if piece == cc::Piece::Pawn {
        out.push(file_char(from.file()));
    } else {
        out.push(letter(piece));
        out.push_str(&disambiguation(from, rivals));
    }
    out.push('x');
    push_square(&mut out, square_from(to));
    push_promotion(&mut out, promotion);
    out
}

/// Nothing, the from-file, the from-rank, or both: the least that tells
/// `from` apart from `rivals`.
fn disambiguation(from: cc::Square, rivals: impl Iterator<Item = cc::Square>) -> String {
    let rivals: Vec<_> = rivals.collect();
    if rivals.is_empty() {
        return String::new();
    }
    let file = file_char(from.file());
    let rank = char::from(b'1' + from.rank() as u8);
    if rivals.iter().all(|r| r.file() != from.file()) {
        file.to_string()
    } else if rivals.iter().all(|r| r.rank() != from.rank()) {
        rank.to_string()
    } else {
        format!("{file}{rank}")
    }
}

fn letter(piece: cc::Piece) -> char {
    match piece {
        cc::Piece::King => 'K',
        cc::Piece::Queen => 'Q',
        cc::Piece::Rook => 'R',
        cc::Piece::Bishop => 'B',
        cc::Piece::Knight => 'N',
        cc::Piece::Pawn => unreachable!("pawns have no letter"),
    }
}

fn file_char(f: cc::File) -> char {
    char::from(b'a' + f as u8)
}

fn push_square(out: &mut String, sq: Square) {
    out.push(char::from(b'a' + sq.file));
    out.push(char::from(b'1' + sq.rank));
}

fn push_promotion(out: &mut String, promotion: Option<PieceKind>) {
    if let Some(kind) = promotion {
        out.push('=');
        out.push(letter(kind_to(kind)));
    }
}

/// A legal engine move as players write it.
pub(crate) fn external(board: &cc::Board, m: cc::Move) -> ChessMove {
    let castles = board.piece_on(m.from) == Some(cc::Piece::King)
        && board.color_on(m.to) == Some(board.side_to_move());
    let mut out = move_from(m);
    if castles {
        out.to = square_from(castling_destination(m));
    }
    out
}

fn piece_at(board: &cc::Board, sq: cc::Square) -> Option<Piece> {
    Some(Piece {
        color: color_from(board.color_on(sq)?),
        kind: kind_from(board.piece_on(sq)?),
    })
}

fn pieces_of(b: &cc::BoardBuilder) -> Board {
    let mut out = Board::empty();
    for sq in cc::Square::ALL {
        if let Some((kind, color)) = b.square(sq) {
            out.set(
                square_from(sq),
                Some(Piece {
                    color: color_from(color),
                    kind: kind_from(kind),
                }),
            );
        }
    }
    out
}

fn color_from(c: cc::Color) -> Color {
    match c {
        cc::Color::White => Color::White,
        cc::Color::Black => Color::Black,
    }
}

fn color_to(c: Color) -> cc::Color {
    match c {
        Color::White => cc::Color::White,
        Color::Black => cc::Color::Black,
    }
}

fn kind_to(k: PieceKind) -> cc::Piece {
    match k {
        PieceKind::Pawn => cc::Piece::Pawn,
        PieceKind::Knight => cc::Piece::Knight,
        PieceKind::Bishop => cc::Piece::Bishop,
        PieceKind::Rook => cc::Piece::Rook,
        PieceKind::Queen => cc::Piece::Queen,
        PieceKind::King => cc::Piece::King,
    }
}

fn kind_from(p: cc::Piece) -> PieceKind {
    match p {
        cc::Piece::Pawn => PieceKind::Pawn,
        cc::Piece::Knight => PieceKind::Knight,
        cc::Piece::Bishop => PieceKind::Bishop,
        cc::Piece::Rook => PieceKind::Rook,
        cc::Piece::Queen => PieceKind::Queen,
        cc::Piece::King => PieceKind::King,
    }
}

fn square_to(s: Square) -> cc::Square {
    cc::Square::new(
        cc::File::index(s.file as usize),
        cc::Rank::index(s.rank as usize),
    )
}

fn square_from(s: cc::Square) -> Square {
    Square::new(s.file() as u8, s.rank() as u8).expect("cozy squares are on the board")
}

fn move_from(m: cc::Move) -> ChessMove {
    ChessMove {
        from: square_from(m.from),
        to: square_from(m.to),
        promotion: m.promotion.map(kind_from),
    }
}

/// cozy-chess writes castling as the king taking its own rook (e1h1); players
/// write the king's two-square move (e1g1).
fn castling_destination(m: cc::Move) -> cc::Square {
    let file = if m.to.file() > m.from.file() {
        cc::File::G
    } else {
        cc::File::C
    };
    cc::Square::new(file, m.from.rank())
}

#[cfg(test)]
mod tests;
