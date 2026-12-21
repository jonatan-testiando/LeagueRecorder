import { describe, expect, it } from "vitest";
import { costliest, eventCost, type CostData } from "./rowCost";

const play = (time: number, kind: string, team_id: number, wpa: number, shares: [number, number][]) => ({
  time, kind, team_id, wpa, shares, before: 0.5, after: 0.5 + wpa, victim: null,
});

const datos = {
  selfPid: 2,
  teamId: 100,
  credit: { deaths_detail: [{ minute: 10, wpa: -0.052 }, { minute: 10.04, wpa: -0.01 }] },
  plays: {
    plays: [
      play(300, "kill", 100, 0.04, [[2, 0.5], [1, 0.5]]),
      play(400, "kill", 100, 0.04, [[1, 1]]),
      play(500, "dragon", 100, 0.05, [[2, 0.2], [1, 0.8]]),
      play(700, "dragon", 200, 0.06, [[7, 1]]),
    ],
  },
  coach: { plays: [{ time: 700, kind: "objective", objective: "dragon", lost: 0.03 }] },
} as unknown as CostData;

describe("eventCost", () => {
  it("una muerte cuesta lo que dice el reparto, y manda la más cercana", () => {
    expect(eventCost({ type: "ChampionKill", subtype: "death" }, 600.5, "against", datos)).toBe(-0.052);
    expect(eventCost({ type: "ChampionKill", subtype: "death" }, 602.6, "against", datos)).toBe(-0.01);
  });

  it("fuera de la tolerancia no hay cifra", () => {
    expect(eventCost({ type: "ChampionKill", subtype: "death" }, 610, "against", datos)).toBeNull();
  });

  it("de lo que hace tu equipo se cuenta solo tu parte", () => {
    expect(eventCost({ type: "ChampionKill", subtype: "kill" }, 301, "for", datos)).toBeCloseTo(0.02);
    expect(eventCost({ type: "DragonKill", subtype: "ally" }, 504, "for", datos)).toBeCloseTo(0.01);
    expect(eventCost({ type: "ChampionKill", subtype: "assist" }, 400, "for", datos)).toBeNull();
  });

  it("un objetivo rival cuesta lo que te cobra el coach, no lo que ganó el rival", () => {
    expect(eventCost({ type: "DragonKill", subtype: "enemy" }, 702, "against", datos)).toBe(-0.03);
    expect(eventCost({ type: "TowerKill", subtype: "enemy" }, 700, "against", datos)).toBeNull();
  });

  it("sin datos de Riot no se inventa nada", () => {
    const vacio: CostData = { selfPid: 2, teamId: 100, credit: null, plays: null, coach: null };
    expect(eventCost({ type: "ChampionKill", subtype: "death" }, 600, "against", vacio)).toBeNull();
    expect(eventCost({ type: "ChampionKill", subtype: "kill" }, 300, "for", vacio)).toBeNull();
  });
});

it("costliest se queda con las que más restan e ignora las que suman o no tienen precio", () => {
  const filas = [
    { key: "a", cost: -0.01 }, { key: "b", cost: -0.05 }, { key: "c", cost: 0.2 },
    { key: "d", cost: null }, { key: "e", cost: -0.03 }, { key: "f", cost: -0.0001 },
  ];
  expect([...costliest(filas, 2)]).toEqual(["b", "e"]);
  expect(costliest(filas, 9).size).toBe(3);
});
