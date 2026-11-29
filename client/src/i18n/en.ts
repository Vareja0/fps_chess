// The English catalogue (plan translations D3): every visible string, by key.
// Text that varies is a function; a sentence naming pieces takes the kinds, so
// each language handles its own grammar (gender, articles). `Catalogue` is this
// object's type, so every other language must have the same keys.
import type { Color, DuelEndReason, PieceKind, ResultReason, WeaponKind } from "../net/protocol";
import type { Trait } from "../game/movement";

const PIECE: Record<PieceKind, string> = { pawn: "pawn", knight: "knight", bishop: "bishop", rook: "rook", queen: "queen", king: "king" };
const cap = (s: string) => s[0].toUpperCase() + s.slice(1);
const s = (n: number) => (n === 1 ? "" : "es");

export const en = {
  title: "FPS Chess",
  /** Dates (History, member since) and decimals (plan translations D7). */
  date: {
    months: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    short: (day: number, month: string, hh: string, mm: string) => `${day} ${month}, ${hh}:${mm}`,
    monthYear: (month: string, year: number) => `${month} ${year}`,
  },
  decimal: ".",
  /** A piece in a sentence ("your rook") and as a label ("Rook"). */
  piece: (k: PieceKind): string => PIECE[k],
  pieceLabel: (k: PieceKind): string => cap(PIECE[k]),
  side: { white: "White", black: "Black" } as Record<Color, string>,
  reason: {
    checkmate: "checkmate",
    king_capture: "king captured",
    king_lost_duel: "king lost its duel",
    stalemate: "stalemate",
    threefold_repetition: "threefold repetition",
    fifty_move_rule: "fifty-move rule",
    bare_kings: "only kings left",
    opponent_left: "opponent left",
    resignation: "resignation",
    timeout: "time",
    draw_agreement: "agreement",
  } as Record<ResultReason, string>,
  /** History's reasons that depend on who left, resigned or ran out of time. */
  sidedReason: {
    opponent_left: { win: "opponent left", loss: "you left" },
    resignation: { win: "opponent resigned", loss: "you resigned" },
    timeout: { win: "opponent ran out of time", loss: "you ran out of time" },
  },
  result: { won: "You win", lost: "You lose", drawn: "Draw" },
  reject: { illegal: "Illegal move", not_your_turn: "Not your turn", wrong_phase: "Wait for the duel to end" },
  duel: {
    reason: { eliminated: "eliminated", timeout: "time up", abandoned: "opponent didn't return" } as Record<DuelEndReason, string>,
    youDidntReturn: "you didn't return",
    ended: (won: boolean, why: string) => `Duel ${won ? "won" : "lost"} — ${why}`,
    waiting: (clock: string) => `Waiting for opponent ${clock}`,
    fight: "Fight!",
    opponentAway: (s: number) => `Opponent disconnected — forfeits in ${s} s`,
    rejoinFailed: "Could not rejoin the match",
    prompt: (mine: PieceKind, theirs: PieceKind) => `Click to fight — your ${PIECE[mine]} vs their ${PIECE[theirs]}`,
    record: (won: number, lost: number) => `Duels: ${won} won · ${lost} lost`,
    /** The board after a duel, from my side (plan duel-view D6). */
    board: {
      took: (a: PieceKind, d: PieceKind, at: string) => `Your ${PIECE[a]} took the ${PIECE[d]} on ${at}.`,
      attackLost: (a: PieceKind, d: PieceKind, at: string) => `Your ${PIECE[a]} was lost; their ${PIECE[d]} holds ${at}.`,
      taken: (a: PieceKind, d: PieceKind, at: string) => `Your ${PIECE[d]} on ${at} was taken by their ${PIECE[a]}.`,
      held: (a: PieceKind, d: PieceKind, at: string) => `Your ${PIECE[d]} held ${at}; their ${PIECE[a]} was lost.`,
    },
  },
  weapon: { pistol: "Pistol", shotgun: "Shotgun", smg: "SMG", assault_rifle: "Assault rifle", heavy: "LMG" } as Record<WeaponKind, string>,
  trait: {
    charge: "Charge",
    double_jump: "Double jump",
    diagonal_dash: "Diagonal dash",
    sprint: "Sprint",
    dash: "Dash",
    blink: "Blink",
  } as Record<Trait, string>,
  history: {
    badge: { win: "W", loss: "L", draw: "D" },
    record: (won: number, lost: number, drawn: number) => `${won} W · ${lost} L · ${drawn} D`,
    played: (n: number) => `${n} match${s(n)} played`,
    loading: "Loading…",
    noDuels: "No duels in this match",
    won: "Won",
    lost: "Lost",
    role: { attacker: "attacker", defender: "defender" },
    matchup: (you: PieceKind, role: string, them: PieceKind, time: string) => `Your ${PIECE[you]} (${role}) vs their ${PIECE[them]} · ${time}`,
    you: "You",
    them: "Them",
    duelist: (who: string, health: number, hits: number, shots: number, accuracy: string) =>
      `${who} ${health} HP · ${hits}/${shots} hits (${accuracy})`,
  },
  leaderboard: {
    empty: "No ranked players yet",
    provisional: "Your rating is provisional (?): play more matches to be ranked.",
  },
  controls: {
    overlay: (move: string) => `Click to play (${move} + mouse)`,
    howTo: (move: string, reload: string, jump: string, trait: string) =>
      `In a duel: ${move} moves, mouse aims, click fires, ${reload} reloads, ${jump} jumps, ${trait} uses your piece's trait.`,
  },
  practice: {
    piece: (kind: PieceKind, weapon: string, trait: string) => `${cap(PIECE[kind])}: ${weapon} · ${trait}`,
  },
  net: {
    unreachable: "Can't reach the server",
    generic: "Something went wrong",
    tooMany: (minutes: number | null) => (minutes === null ? "Too many attempts, try again later" : `Too many attempts, try again in ${minutes} min`),
    wrongLogin: "Wrong username or password",
    usernameTaken: "Username is taken",
    usernameRules: "Username: 3-20 characters, letters A-Z, digits, _ and -",
    passwordLength: "Password must be 8-128 characters",
    accountsDown: "Accounts are unavailable",
    historyDown: "Match history is unavailable",
    matchNotFound: "Match not found",
    profileDown: "Your profile is unavailable",
    leaderboardDown: "Leaderboard is unavailable",
    wrongPassword: "Wrong password",
    othersNotLoggedOut: "Password changed, but other devices could not be logged out",
  },
  name: {
    empty: "Name can't be empty",
    tooLong: "Name must be at most 24 characters",
    chars: "Only letters, numbers, spaces, _ and -",
  },
  account: {
    enterPassword: "Enter your password",
    mismatch: "Passwords don't match",
    changed: "Password changed",
    deleted: "Account deleted",
    loggedOutAll: "Logged out everywhere",
    expired: "Login expired — play as guest",
  },
  flow: {
    connectionLost: "Connection lost",
    rejoining: "Connection lost, rejoining…",
    inviteExpired: "Invite expired",
    ownInvite: "You can't join your own invite",
    inviteGone: "This invite has expired or was already used",
    practiceFailed: "Couldn't start practice",
    splash: (side: string, opponent: string, control: string) => `You are ${side} vs ${opponent} · ${control}`,
    dummy: "Target dummy",
  },
  action: {
    forward: "Move forward",
    back: "Move back",
    left: "Move left",
    right: "Move right",
    jump: "Jump",
    trait: "Trait",
    reload: "Reload",
  },
  connection: {
    poor: (ms: number | null) => `Poor connection: ${ms === null ? "no response" : `${ms} ms`}`,
  },
  practiceMode: { strafe: "Strafing (M)", still: "Still (M)" },
  menu: {
    confirmDelete: "Confirm delete?",
    deleteAccount: "Delete account",
    rating: (r: string) => `Rating ${r}`,
    random: "Random",
    starting: "Starting…",
    startPractice: "Start practice",
    pressKey: "Press a key…",
    keyRefused: "That key can't be used",
    swapped: (action: string) => `Swapped with ${action}`,
    waitingFriend: "Waiting for your friend…",
    joining: "Joining…",
    searching: "Searching for an opponent…",
    noMatches: "No matches yet",
    memberSince: (when: string) => `Member since ${when}`,
    winRate: (rate: string) => `${rate} win rate`,
    graphEmpty: "Play a match to see your rating over time",
    duelsLabel: "Duels",
    graphLabel: "Rating over recent matches",
    boardLabel: "Chess board preview",
  },
  hud: {
    resign: "Resign",
    confirmResign: "Confirm resign?",
    rematch: "Rematch",
    rematchOffered: "Rematch offered…",
  },
};

export type Catalogue = typeof en;
