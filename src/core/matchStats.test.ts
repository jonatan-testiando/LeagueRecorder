import { describe, expect, it } from "vitest";
import {
  championInitials,
  computeKDA,
  countObjectives,
  formatDuration,
  kdaRatio,
  lpDeltas,
  outcome,
  queueKey,
} from "./matchStats";

// Solo importan `type` y `subtype`; el resto de campos del evento no se lee.
const ev = (type: string, subtype: string) => ({ type, subtype }) as never;

describe("KDA", () => {
  it("cuenta kills, muertes y asistencias e ignora otros eventos", () => {
    const kda = computeKDA([
      ev("ChampionKill", "kill"),
      ev("ChampionKill", "kill"),
      ev("ChampionKill", "death"),
      ev("ChampionKill", "assist"),
      ev("DragonKill", "ally"),
    ]);
    expect(kda).toEqual({ kills: 2, deaths: 1, assists: 1 });
  });

  it("ratio con dos decimales y 'Perfect' sin muertes", () => {
    expect(kdaRatio({ kills: 2, deaths: 3, assists: 5 })).toBe("2.33");
    expect(kdaRatio({ kills: 4, deaths: 0, assists: 1 })).toBe("Perfect");
  });
});

it("countObjectives solo cuenta objetivos del equipo propio", () => {
  expect(
    countObjectives([
      ev("DragonKill", "ally"),
      ev("BaronKill", "ally"),
      ev("HeraldKill", "enemy"),
      ev("ChampionKill", "ally"),
    ])
  ).toBe(2);
});

it("outcome reconoce español e inglés", () => {
  expect(outcome("Victoria")).toBe("victory");
  expect(outcome("WIN")).toBe("victory");
  expect(outcome("Derrota")).toBe("defeat");
  expect(outcome("Defeat")).toBe("defeat");
  expect(outcome("Remake")).toBe("unknown");
});

it("championInitials", () => {
  expect(championInitials("Ahri")).toBe("AH");
  expect(championInitials("Lee Sin")).toBe("LS");
  expect(championInitials("Kai'Sa")).toBe("KS");
  expect(championInitials("unknown")).toBe("?");
  expect(championInitials("")).toBe("?");
});

it("formatDuration", () => {
  expect(formatDuration(1865.9)).toBe("31:05");
  expect(formatDuration(0)).toBe("0:00");
});

describe("lpDeltas", () => {
  const m = (id: string, date: string, tier: string, division: string, lp: number, queue = 420) => ({
    id, date, queue, rank_tier: tier, rank_division: division, rank_lp: lp,
  });

  it("resta contra la partida anterior en orden de fecha", () => {
    const d = lpDeltas([
      m("b", "2026-11-02", "GOLD", "II", 40),
      m("a", "2026-11-01", "GOLD", "II", 20),
      m("c", "2026-11-03", "GOLD", "II", 22),
    ]);
    expect(Object.fromEntries(d)).toEqual({ b: 20, c: -18 });
  });

  it("cruza ascensos y la entrada a Maestro", () => {
    const d = lpDeltas([
      m("a", "2026-11-01", "GOLD", "I", 90),
      m("b", "2026-11-02", "PLATINUM", "IV", 10),
      m("c", "2026-11-03", "DIAMOND", "I", 90),
      m("d", "2026-11-04", "MASTER", "I", 16),
    ]);
    expect(d.get("b")).toBe(20);
    expect(d.get("d")).toBe(26);
  });

  it("descarta otras colas, ceros, saltos de más de 60 y rangos desconocidos", () => {
    const d = lpDeltas([
      m("a", "2026-11-01", "GOLD", "II", 20),
      m("flex", "2026-11-02", "GOLD", "II", 40, 440),
      m("cero", "2026-11-03", "GOLD", "II", 40),
      m("salto", "2026-11-04", "GOLD", "I", 40),
      m("raro", "2026-11-05", "WOOD", "I", 10),
    ]);
    expect(d.size).toBe(0);
  });
});

it("queueKey", () => {
  expect(queueKey(420)).toBe("Ranked Solo/Duo");
  expect(queueKey(450)).toBe("ARAM");
  expect(queueKey(0)).toBe("Custom");
  expect(queueKey(1700)).toBe("Other queue");
  expect(queueKey(undefined)).toBe("Other queue");
});
