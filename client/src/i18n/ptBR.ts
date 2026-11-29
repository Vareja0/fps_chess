// The Brazilian Portuguese catalogue (plan translations D1, D8). Pieces have a
// gender (a torre, a dama; o peão, o cavalo, o bispo, o rei), so sentences that
// name them go through the helpers below.
import type { Catalogue } from "./en";
import type { PieceKind } from "../net/protocol";

const PIECE: Record<PieceKind, string> = { pawn: "peão", knight: "cavalo", bishop: "bispo", rook: "torre", queen: "dama", king: "rei" };
const FEMININE: Record<PieceKind, boolean> = { pawn: false, knight: false, bishop: false, rook: true, queen: true, king: false };
const cap = (s: string) => s[0].toUpperCase() + s.slice(1);
/** The gender ending: "o" or "a". */
const o = (k: PieceKind) => (FEMININE[k] ? "a" : "o");
/** "seu peão" / "sua torre". */
const yours = (k: PieceKind) => `${FEMININE[k] ? "sua" : "seu"} ${PIECE[k]}`;
/** "o peão adversário" / "a torre adversária". */
const theirs = (k: PieceKind) => `${o(k)} ${PIECE[k]} adversári${o(k)}`;
/** "pelo peão adversário" / "pela torre adversária". */
const byTheirs = (k: PieceKind) => `pel${o(k)} ${PIECE[k]} adversári${o(k)}`;
const plural = (n: number, word: string) => (n === 1 ? word : `${word}s`);

export const ptBR: Catalogue = {
  title: "FPS Chess",
  date: {
    months: ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"],
    short: (day, month, hh, mm) => `${day} ${month}, ${hh}:${mm}`,
    monthYear: (month, year) => `${month} de ${year}`,
  },
  decimal: ",",
  piece: (k) => PIECE[k],
  pieceLabel: (k) => cap(PIECE[k]),
  side: { white: "Brancas", black: "Pretas" },
  reason: {
    checkmate: "xeque-mate",
    king_capture: "rei capturado",
    king_lost_duel: "o rei perdeu o duelo",
    stalemate: "afogamento",
    threefold_repetition: "repetição tripla",
    fifty_move_rule: "regra dos 50 lances",
    bare_kings: "só restaram os reis",
    opponent_left: "o adversário saiu",
    resignation: "desistência",
    timeout: "tempo",
    draw_agreement: "acordo",
  },
  sidedReason: {
    opponent_left: { win: "o adversário saiu", loss: "você saiu" },
    resignation: { win: "o adversário desistiu", loss: "você desistiu" },
    timeout: { win: "o tempo do adversário acabou", loss: "seu tempo acabou" },
  },
  result: { won: "Você venceu", lost: "Você perdeu", drawn: "Empate" },
  reject: { illegal: "Lance ilegal", not_your_turn: "Não é sua vez", wrong_phase: "Espere o duelo terminar" },
  duel: {
    reason: { eliminated: "eliminado", timeout: "tempo esgotado", abandoned: "o adversário não voltou" },
    youDidntReturn: "você não voltou",
    ended: (won, why) => `Duelo ${won ? "vencido" : "perdido"} — ${why}`,
    waiting: (clock) => `Esperando o adversário ${clock}`,
    fight: "Lute!",
    opponentAway: (s) => `Adversário desconectado — perde em ${s} s`,
    rejoinFailed: "Não foi possível voltar à partida",
    prompt: (mine, them) => `Clique para lutar — ${yours(mine)} contra ${theirs(them)}`,
    record: (won, lost) => `Duelos: ${won} ${plural(won, "vencido")} · ${lost} ${plural(lost, "perdido")}`,
    board: {
      took: (a, d, at) => `${cap(yours(a))} tomou ${o(d)} ${PIECE[d]} em ${at}.`,
      attackLost: (a, d, at) => `${cap(yours(a))} foi perdid${o(a)}; ${theirs(d)} segue em ${at}.`,
      taken: (a, d, at) => `${cap(yours(d))} em ${at} foi tomad${o(d)} ${byTheirs(a)}.`,
      held: (a, d, at) => `${cap(yours(d))} segurou ${at}; ${theirs(a)} foi perdid${o(a)}.`,
    },
  },
  weapon: { pistol: "Pistola", shotgun: "Escopeta", smg: "Submetralhadora", assault_rifle: "Fuzil de assalto", heavy: "Metralhadora" },
  trait: {
    charge: "Investida",
    double_jump: "Pulo duplo",
    diagonal_dash: "Avanço diagonal",
    sprint: "Corrida",
    dash: "Avanço",
    blink: "Teleporte",
  },
  history: {
    badge: { win: "V", loss: "D", draw: "E" },
    record: (won, lost, drawn) => `${won} V · ${lost} D · ${drawn} E`,
    played: (n) => `${n} ${plural(n, "partida")} ${plural(n, "jogada")}`,
    loading: "Carregando…",
    noDuels: "Nenhum duelo nesta partida",
    won: "Vencido",
    lost: "Perdido",
    role: { attacker: "atacante", defender: "defensor" },
    matchup: (you, role, them, time) => `${cap(yours(you))} (${role}) contra ${theirs(them)} · ${time}`,
    you: "Você",
    them: "Adversário",
    duelist: (who, health, hits, shots, accuracy) => `${who} ${health} HP · ${hits}/${shots} ${plural(hits, "acerto")} (${accuracy})`,
  },
  leaderboard: {
    empty: "Nenhum jogador no ranking ainda",
    provisional: "Seu rating é provisório (?): jogue mais partidas para entrar no ranking.",
  },
  controls: {
    overlay: (move) => `Clique para jogar (${move} + mouse)`,
    howTo: (move, reload, jump, trait) =>
      `Num duelo: ${move} move, o mouse mira, o clique atira, ${reload} recarrega, ${jump} pula, ${trait} usa a habilidade da sua peça.`,
  },
  practice: {
    piece: (kind, weapon, trait) => `${cap(PIECE[kind])}: ${weapon} · ${trait}`,
  },
  net: {
    unreachable: "Não foi possível conectar ao servidor",
    generic: "Algo deu errado",
    tooMany: (minutes) => (minutes === null ? "Muitas tentativas, tente de novo mais tarde" : `Muitas tentativas, tente de novo em ${minutes} min`),
    wrongLogin: "Usuário ou senha incorretos",
    usernameTaken: "Esse nome de usuário já existe",
    usernameRules: "Usuário: de 3 a 20 caracteres, letras A-Z, dígitos, _ e -",
    passwordLength: "A senha deve ter de 8 a 128 caracteres",
    accountsDown: "As contas estão indisponíveis",
    historyDown: "O histórico de partidas está indisponível",
    matchNotFound: "Partida não encontrada",
    profileDown: "Seu perfil está indisponível",
    leaderboardDown: "O ranking está indisponível",
    wrongPassword: "Senha incorreta",
    othersNotLoggedOut: "Senha alterada, mas não foi possível desconectar os outros dispositivos",
  },
  name: {
    empty: "O nome não pode ficar vazio",
    tooLong: "O nome deve ter no máximo 24 caracteres",
    chars: "Só letras, números, espaços, _ e -",
  },
  account: {
    enterPassword: "Digite sua senha",
    mismatch: "As senhas não coincidem",
    changed: "Senha alterada",
    deleted: "Conta excluída",
    loggedOutAll: "Desconectado de todos os dispositivos",
    expired: "Login expirado — jogue como convidado",
  },
  flow: {
    connectionLost: "Conexão perdida",
    rejoining: "Conexão perdida, voltando à partida…",
    inviteExpired: "Convite expirado",
    ownInvite: "Você não pode entrar no seu próprio convite",
    inviteGone: "Este convite expirou ou já foi usado",
    practiceFailed: "Não foi possível começar o treino",
    splash: (side, opponent, control) => `Você joga de ${side} contra ${opponent} · ${control}`,
    dummy: "Boneco de treino",
  },
  action: {
    forward: "Andar para frente",
    back: "Andar para trás",
    left: "Andar para a esquerda",
    right: "Andar para a direita",
    jump: "Pular",
    trait: "Habilidade",
    reload: "Recarregar",
  },
  connection: {
    poor: (ms) => `Conexão ruim: ${ms === null ? "sem resposta" : `${ms} ms`}`,
  },
  practiceMode: { strafe: "Andando de lado (M)", still: "Parado (M)" },
  menu: {
    confirmDelete: "Confirmar exclusão?",
    deleteAccount: "Excluir conta",
    rating: (r) => `Rating ${r}`,
    random: "Aleatória",
    starting: "Começando…",
    startPractice: "Começar treino",
    pressKey: "Aperte uma tecla…",
    keyRefused: "Essa tecla não pode ser usada",
    swapped: (action) => `Trocada com ${action}`,
    waitingFriend: "Esperando seu amigo…",
    joining: "Entrando…",
    searching: "Procurando um adversário…",
    noMatches: "Nenhuma partida ainda",
    memberSince: (when) => `Membro desde ${when}`,
    winRate: (rate) => `${rate} de vitórias`,
    graphEmpty: "Jogue uma partida para ver seu rating ao longo do tempo",
    duelsLabel: "Duelos",
    graphLabel: "Rating nas últimas partidas",
    boardLabel: "Prévia do tabuleiro",
  },
  hud: {
    resign: "Desistir",
    confirmResign: "Confirmar desistência?",
    rematch: "Revanche",
    rematchOffered: "Revanche oferecida…",
  },
};
