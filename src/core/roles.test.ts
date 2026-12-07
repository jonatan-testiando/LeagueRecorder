import { describe, expect, it } from "vitest";
import { roleLabel, sameRole } from "./roles";
import { LANES, laneLabel } from "./lanes";

describe("roleLabel", () => {
  it("normaliza el vocabulario de Riot y el del entrenamiento a la misma etiqueta", () => {
    expect(roleLabel("MIDDLE")).toBe("Mid");
    expect(roleLabel("MID")).toBe("Mid");
    expect(roleLabel("BOTTOM")).toBe("Bot");
    expect(roleLabel("ADC")).toBe("Bot");
    expect(roleLabel("UTILITY")).toBe("Support");
    expect(roleLabel("JG")).toBe("Jungle");
  });

  it("ignora mayúsculas y espacios", () => {
    expect(roleLabel("  support ")).toBe("Support");
  });

  it("devuelve el valor original si no lo reconoce y vacío si no hay valor", () => {
    expect(roleLabel("ROAMER")).toBe("ROAMER");
    expect(roleLabel(null)).toBe("");
    expect(roleLabel(undefined)).toBe("");
  });
});

describe("sameRole", () => {
  it("empareja vocabularios distintos del mismo puesto", () => {
    expect(sameRole("UTILITY", "SUPPORT")).toBe(true);
    expect(sameRole("BOTTOM", "adc")).toBe(true);
  });

  it("no da por iguales dos puestos vacíos ni puestos distintos", () => {
    expect(sameRole(null, "")).toBe(false);
    expect(sameRole("TOP", "MID")).toBe(false);
  });
});

describe("laneLabel", () => {
  const t = (k: string) => `t(${k})`;

  it("traduce la etiqueta canónica del carril", () => {
    expect(LANES.map((l) => laneLabel(l, t))).toEqual([
      "t(Top)", "t(Jungle)", "t(Mid)", "t(Bot)", "t(Support)",
    ]);
  });

  it("devuelve la entrada tal cual cuando no hay etiqueta", () => {
    expect(laneLabel("", t)).toBe("");
  });
});
