import type { CoachMatch, MatchPlays, PlayerCredit } from "../../core/tauri-ipc";

/**
 * Lo que un suceso de la partida movió TU probabilidad de victoria (−0,052 =
 * «−5,2 %»), o null si no se sabe. Es la cifra de cada fila de Revisión.
 *
 * Tiene que decir lo MISMO que la pestaña Resumen, que está al lado, así que
 * cada clase sale de donde sale allí:
 *  - tus muertes, del reparto (la muerte y su parte del objetivo que vino
 *    detrás);
 *  - los objetivos rivales, solo los que el coach te cobra, con tu parte;
 *  - lo que hizo tu equipo, tu parte de esa jugada.
 *
 * No se inventa: lo que no tiene jugada en la timeline de Riot, o no te toca,
 * se queda sin cifra.
 */
export interface CostData {
  /** Quien grabó (1-10). */
  selfPid: number;
  teamId: number;
  credit: Pick<PlayerCredit, "deaths_detail"> | null;
  plays: Pick<MatchPlays, "plays"> | null;
  coach: Pick<CoachMatch, "plays"> | null;
}

/** Cuánto se separan la hora del suceso y la de Riot, ya sin el desfase del
 *  vídeo. Los objetivos llegan por la API en directo con más holgura. */
const MISMA_JUGADA_S = 3;
const MISMO_OBJETIVO_S = 6;

/** Suceso grabado → tipo de jugada de `winprob.rs`. */
const JUGADA_DE: Record<string, string> = {
  DragonKill: "dragon",
  BaronKill: "baron",
  HeraldKill: "herald",
  HordeKill: "grubs",
  TowerKill: "tower",
  InhibKill: "inhibitor",
};

/** El más cercano a `t` de los que cumplen, dentro de la tolerancia. */
function cercano<T>(lista: readonly T[], hora: (x: T) => number, t: number, tol: number, vale: (x: T) => boolean): T | null {
  let mejor: T | null = null;
  let dist = Infinity;
  for (const x of lista) {
    if (!vale(x)) continue;
    const d = Math.abs(hora(x) - t);
    if (d <= tol && d < dist) {
      mejor = x;
      dist = d;
    }
  }
  return mejor;
}

export function eventCost(
  ev: { type: string; subtype?: string | null },
  /** Segundos de PARTIDA. */
  t: number,
  side: "for" | "against" | null,
  d: CostData
): number | null {
  if (side === "against") {
    if (ev.type === "ChampionKill") {
      const m = cercano(d.credit?.deaths_detail ?? [], (x) => x.minute * 60, t, MISMA_JUGADA_S, () => true);
      return typeof m?.wpa === "number" ? m.wpa : null;
    }
    const kind = JUGADA_DE[ev.type];
    if (!kind) return null;
    const p = cercano(d.coach?.plays ?? [], (x) => x.time, t, MISMO_OBJETIVO_S, (x) => x.kind === "objective" && x.objective === kind);
    return p ? -p.lost : null;
  }
  if (side === "for") {
    // Las placas llegan como una torre con su subtipo, y son otra jugada.
    const kind = ev.type === "ChampionKill" ? "kill" : ev.subtype === "plate" ? "plate" : JUGADA_DE[ev.type];
    if (!kind) return null;
    const mia = (s: [number, number][]) => s.find(([pid]) => pid === d.selfPid)?.[1] ?? 0;
    const p = cercano(
      d.plays?.plays ?? [],
      (x) => x.time,
      t,
      kind === "kill" ? MISMA_JUGADA_S : MISMO_OBJETIVO_S,
      (x) => x.kind === kind && x.team_id === d.teamId && mia(x.shares) > 0
    );
    return p ? p.wpa * mia(p.shares) : null;
  }
  return null;
}

/** ¿Se lee como algo más que «0,0 %»? */
export const costShows = (cost: number | null): cost is number => cost != null && Math.abs(cost) >= 0.0005;

/** Las `n` filas que más te costaron, por su clave. */
export function costliest(rows: readonly { key: string; cost: number | null }[], n: number): Set<string> {
  return new Set(
    rows
      .filter((r) => costShows(r.cost) && r.cost < 0)
      .sort((a, b) => (a.cost as number) - (b.cost as number))
      .slice(0, n)
      .map((r) => r.key)
  );
}
