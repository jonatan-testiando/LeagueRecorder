import { describe, expect, it } from "vitest";
import { leadSummary } from "./leadSummary";

const min = (n: number) => Array.from({ length: n }, (_, i) => i);

describe("leadSummary", () => {
  it("por delante toda la partida: sin minuto de cambio", () => {
    const s = leadSummary(min(4), [0, 400, 1200, 900], 100);
    expect(s).toMatchObject({ end: "ahead", final: 900, since: null, best: { value: 1200, minute: 2 } });
  });

  it("dice desde cuándo no volvió a cambiar de lado", () => {
    const s = leadSummary(min(6), [0, 500, -300, 200, -800, -1500], 100);
    expect(s).toMatchObject({ end: "behind", since: 4, best: { value: 500, minute: 1 }, worst: { value: -1500, minute: 5 } });
  });

  it("un cruce dentro del margen no es un cambio", () => {
    expect(leadSummary(min(4), [0, -50, 300, 900], 100)?.since).toBeNull();
  });

  it("acabar dentro del margen es acabar igualado", () => {
    expect(leadSummary(min(3), [0, 900, 60], 100)).toMatchObject({ end: "even", since: null });
  });

  it("con menos de dos puntos no hay nada que contar", () => {
    expect(leadSummary([0], [0], 100)).toBeNull();
  });
});
