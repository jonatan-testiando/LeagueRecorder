import { describe, expect, it } from "vitest";
import type { MatchEvent, TimelineMarker } from "../types";
import { describeEvent } from "./eventText";
import { individualEvents } from "./matchEvents";
import { sideOfEvent } from "../features/player/components/eventMeta";

const vivo = (type: string, time: number, subtype?: string): MatchEvent => ({ type, time, subtype, description: "Tower destroyed" });
const marca = (event_type: string, time: number, description = ""): TimelineMarker =>
  ({ event_type, time, description }) as TimelineMarker;
const t = (s: string) => s;

describe("individualEvents: estructuras", () => {
  it("una torre sin bando es del rival, y su marcador no la repite", () => {
    const evs = individualEvents([vivo("TowerKill", 600)], [marca("tower", 601, "Torre destruida")]);
    expect(evs).toHaveLength(1);
    expect(evs[0].subtype).toBe("enemy");
    expect(sideOfEvent(evs[0])).toBe("for");
    expect(describeEvent(evs[0], t)).toBe("Enemy tower destroyed");
  });

  it("una torre que solo trae Riot también cae a favor", () => {
    const [ev] = individualEvents([], [marca("tower", 600, "Torre destruida")]);
    expect(sideOfEvent(ev)).toBe("for");
  });

  it("las placas no se cuentan como torres ni salen en la tira", () => {
    const evs = individualEvents([], [marca("plate", 300, "Placa de torre obtenida"), marca("plate", 320, "Placa de torre obtenida")]);
    expect(evs.map(sideOfEvent)).toEqual([null, null]);
  });

  it("el inhibidor viene guardado como placa: se reconoce y no se duplica", () => {
    const m = [marca("plate", 1500, "Estructura abatida")];
    expect(individualEvents([], m)[0].type).toBe("InhibKill");
    expect(individualEvents([vivo("InhibKill", 1501)], m)).toHaveLength(1);
  });
});
