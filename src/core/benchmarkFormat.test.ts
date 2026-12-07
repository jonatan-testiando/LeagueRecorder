// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import {
  METRIC_META,
  bandLabel,
  effectivePercentile,
  formatMetricValue,
  headlineMetrics,
  metricLabel,
  metricLever,
  metricOrder,
  sortByRelevance,
} from "./benchmarkFormat";

afterEach(() => {
  document.documentElement.lang = "";
});

describe("formatMetricValue", () => {
  it("en inglés usa punto y % pegado", () => {
    document.documentElement.lang = "en";
    expect(formatMetricValue("cs_per_min", 7.66)).toBe("7.7");
    expect(formatMetricValue("kill_participation", 0.625)).toBe("63%");
    expect(formatMetricValue("gold_per_min", 412.6)).toBe("413");
    expect(formatMetricValue("deaths_per_game", 6.4)).toBe("6.4");
    expect(formatMetricValue("deaths_per_game", 8)).toBe("8");
  });

  it("en español usa coma decimal y separa el %", () => {
    document.documentElement.lang = "es";
    expect(formatMetricValue("cs_per_min", 7.66)).toBe("7,7");
    expect(formatMetricValue("kill_participation", 0.5)).toMatch(/^50\s%$/);
  });

  it("las diferencias llevan siempre signo y el cero no", () => {
    expect(formatMetricValue("gold_diff_15", 312.4)).toBe("+312");
    expect(formatMetricValue("gold_diff_15", -87.6)).toBe("−88");
    expect(formatMetricValue("gold_diff_15", 0)).toBe("0");
  });

  it("una métrica desconocida se escribe como tasa con un decimal", () => {
    document.documentElement.lang = "en";
    expect(formatMetricValue("nueva_metrica", 2)).toBe("2.0");
  });
});

it("effectivePercentile pone el 100 siempre en el lado bueno", () => {
  const c = (percentile: number | null, lower_is_better: boolean) =>
    ({ percentile, lower_is_better }) as never;
  expect(effectivePercentile(c(90, true))).toBe(10);
  expect(effectivePercentile(c(90, false))).toBe(90);
  expect(effectivePercentile(c(null, false))).toBeNull();
});

describe("orden por puesto", () => {
  it("cada orden contiene las 17 métricas exactamente una vez", () => {
    const todas = Object.keys(METRIC_META).sort();
    for (const role of ["TOP", "JUNGLE", "UTILITY"]) {
      expect([...metricOrder(role)].sort()).toEqual(todas);
    }
  });

  it("acepta los dos vocabularios del puesto", () => {
    expect(metricOrder("UTILITY")).toBe(metricOrder("support"));
    expect(metricOrder("UTILITY")[0]).toBe("vision_score_per_min");
    expect(metricOrder(null)[0]).toBe("cs_per_min");
    expect(headlineMetrics("JUNGLE")[0]).toBe("kill_participation");
  });

  it("sortByRelevance deja las desconocidas al final y no muta la entrada", () => {
    const filas = [{ metric: "zzz" }, { metric: "kda" }, { metric: "cs_per_min" }];
    const copia = [...filas];
    expect(sortByRelevance(filas, "TOP").map((r) => r.metric)).toEqual(["cs_per_min", "kda", "zzz"]);
    expect(filas).toEqual(copia);
  });
});

it("etiquetas con respaldo para claves desconocidas", () => {
  expect(bandLabel("medio")).toBe("Gold–Emerald");
  expect(bandLabel("otro")).toBeNull();
  expect(bandLabel(null)).toBeNull();
  expect(metricLabel("kda")).toBe("KDA");
  expect(metricLabel("x")).toBe("x");
  expect(metricLever("kills_per_game")).toBeNull();
  expect(metricLever("deaths_per_game")).toBe("dying less");
});
