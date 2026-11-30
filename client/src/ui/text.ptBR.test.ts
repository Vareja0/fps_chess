import { afterEach, beforeEach, describe, expect, test } from "vitest";
import { setLanguage } from "../i18n/i18n";
import {
  accountRecordText,
  duelEndedText,
  duelRows,
  fightPrompt,
  historyRow,
  howToPlayControls,
  leaderboardView,
  memberSinceText,
  opponentLabel,
  playedText,
  practicePieceText,
  practiceStatsText,
  recordText,
  rejectText,
  resultText,
  sideName,
  traitName,
  weaponName,
} from "./text";
import { outcomeText } from "./outcome";
import type { DuelEntry, HistoryEntry, MatchDetail } from "../net/history";

beforeEach(() => setLanguage("pt-BR"));
afterEach(() => setLanguage("en"));

const sq = (name: string) => ({ file: name.charCodeAt(0) - 97, rank: Number(name[1]) - 1 });

describe("L3: the client's text in Brazilian Portuguese (plan translations)", () => {
  test("results, rejections, sides", () => {
    expect(resultText({ winner: "white", reason: "checkmate" }, "white")).toBe("Você venceu — xeque-mate");
    expect(resultText({ winner: null, reason: "stalemate" }, "white")).toBe("Empate — afogamento");
    expect(rejectText("not_your_turn")).toBe("Não é sua vez");
    expect(sideName("black")).toBe("Pretas");
    expect(opponentLabel("Bot", "easy")).toBe("Bot (Fácil)");
    expect(opponentLabel("Bot", "normal")).toBe("Bot (Normal)");
    expect(opponentLabel("Bot", "hard")).toBe("Bot (Difícil)");
  });

  test("duels: the end line, the prompt and the board line agree with each piece's gender", () => {
    expect(duelEndedText({ winner: "attacker", reason: "timeout" }, "attacker")).toBe("Duelo vencido — tempo esgotado");
    expect(fightPrompt("rook", "pawn")).toBe("Clique para lutar — sua torre contra o peão adversário");
    expect(fightPrompt("pawn", "queen")).toBe("Clique para lutar — seu peão contra a dama adversária");
    const board = (myRole: "attacker" | "defender", winner: "attacker" | "defender") =>
      outcomeText({ winner, reason: "eliminated", attacker: "rook", defender: "knight", myRole, square: sq("d5") }).board;
    expect(board("attacker", "attacker")).toBe("Sua torre tomou o cavalo em d5.");
    expect(board("attacker", "defender")).toBe("Sua torre foi perdida; o cavalo adversário segue em d5.");
    expect(board("defender", "attacker")).toBe("Seu cavalo em d5 foi tomado pela torre adversária.");
    expect(board("defender", "defender")).toBe("Seu cavalo segurou d5; a torre adversária foi perdida.");
    expect(recordText({ won: 1, lost: 2 })).toBe("Duelos: 1 vencido · 2 perdidos");
  });

  test("weapons, traits, practice cards, controls", () => {
    expect(weaponName("heavy")).toBe("Metralhadora");
    expect(traitName("double_jump")).toBe("Pulo duplo");
    expect(practicePieceText("rook")).toBe("Torre: Fuzil de assalto · Corrida");
    const keys = { forward: "W", back: "S", left: "A", right: "D", jump: "Espaço", trait: "Shift", reload: "R" };
    expect(howToPlayControls(keys)).toBe(
      "Num duelo: WASD move, o mouse mira, o clique atira, R recarrega, Espaço pula, Shift usa a habilidade da sua peça.",
    );
  });

  test("history: badge, reason, date; record and played count", () => {
    const loss: HistoryEntry = {
      id: "1",
      color: "white",
      opponent: { name: "trinity", account: true },
      result: "loss",
      reason: "resignation",
      rating_before: 1200,
      rating_after: 1190,
      started_at: "2026-11-21T14:00:00Z",
      finished_at: "2026-11-21T14:30:05Z",
      time_control: "3+2",
    };
    const row = historyRow(loss, "UTC");
    expect(row.badge).toBe("D");
    expect(row.reason).toBe("você desistiu");
    expect(row.when).toBe("21 nov, 14:30");
    expect(memberSinceText("2026-02-03T00:00:00Z")).toBe("fev de 2026");
    expect(accountRecordText({ matches_played: 5, matches_won: 3, matches_drawn: 1 })).toBe("3 V · 1 D · 1 E");
    expect(playedText(1)).toBe("1 partida jogada");
    expect(playedText(4)).toBe("4 partidas jogadas");
  });

  test("a duel row of an open match", () => {
    const duel: DuelEntry = {
      order: 1,
      move: { from: sq("b4"), to: sq("d5"), promotion: null },
      arena: "crucible",
      role: "attacker",
      won: true,
      reason: "eliminated",
      duration_ms: 42500,
      you: { piece: "knight", health: 100, shots: 12, hits: 8 },
      opponent: { piece: "queen", health: 0, shots: 10, hits: 1 },
    };
    const detail = { duels: [duel] } as MatchDetail;
    expect(duelRows(detail)[0]).toMatchObject({
      title: "1. Nxd5 · Crucible",
      outcome: "Vencido",
      reason: "eliminado",
      matchup: "Seu cavalo (atacante) contra a dama adversária · 0:42",
      you: "Você 100 HP · 8/12 acertos (67%)",
      them: "Adversário 0 HP · 1/10 acerto (10%)",
    });
  });

  test("practice stats use a decimal comma; the leaderboard's lines", () => {
    expect(practiceStatsText({ shots: 4, hits: 3, lastTtkMs: 1240, bestTtkMs: null })).toEqual({
      shots: "4",
      hits: "3",
      accuracy: "75%",
      last: "1,24 s",
      best: "—",
    });
    expect(leaderboardView({ entries: [], you: null }).empty).toBe("Nenhum jogador no ranking ainda");
  });
});
