// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { clock, matchAge, mmss, relativeDay } from "./time";

const t = (k: string, vars?: Record<string, string | number>) =>
  vars ? `${k}|${JSON.stringify(vars)}` : k;

describe("clock y mmss", () => {
  it("clock rellena los minutos y mmss no", () => {
    expect(clock(305)).toBe("05:05");
    expect(mmss(305)).toBe("5:05");
    expect(clock(3725)).toBe("62:05");
  });

  it("truncan en vez de redondear", () => {
    expect(clock(59.6)).toBe("00:59");
    expect(mmss(59.6)).toBe("0:59");
  });

  it("tratan negativos, NaN e infinito como cero", () => {
    for (const v of [-5, NaN, Infinity]) {
      expect(clock(v)).toBe("00:00");
      expect(mmss(v)).toBe("0:00");
    }
  });
});

describe("fechas relativas", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2026, 10, 20, 12, 0, 0)); // 20 nov 2026, 12:00 local
    document.documentElement.lang = "es";
  });
  afterEach(() => vi.useRealTimers());

  it("relativeDay: hoy, ayer y hace N días", () => {
    expect(relativeDay("2026-11-20 08:00:00", t)).toBe("today");
    expect(relativeDay("2026-11-19 23:59:00", t)).toBe("yesterday");
    expect(relativeDay("2026-11-17 10:00:00", t)).toBe('{d}d ago|{"d":3}');
  });

  it("relativeDay: a partir de una semana escribe el día, con año si no es el actual", () => {
    expect(relativeDay("2026-11-01 10:00:00", t)).not.toMatch(/2026/);
    expect(relativeDay("2025-11-01 10:00:00", t)).toMatch(/2025/);
  });

  it("relativeDay y matchAge devuelven la fecha cruda si no se puede leer", () => {
    expect(relativeDay("basura 12:00", t)).toBe("basura");
    expect(matchAge("basura 12:00", t)).toBe("basura");
  });

  it("matchAge elige la unidad por la distancia", () => {
    expect(matchAge("2026-11-20 11:59:00", t)).toBe("just now");
    expect(matchAge("2026-11-20 11:30:00", t)).toBe('{m} min ago|{"m":30}');
    expect(matchAge("2026-11-20 07:00:00", t)).toBe('{h} h ago|{"h":5}');
    expect(matchAge("2026-11-17 12:00:00", t)).toBe('{d}d ago|{"d":3}');
    expect(matchAge("2026-11-04 12:00:00", t)).toBe('{d} d ago · {date}|{"d":16,"date":"04/11"}');
  });
});
