import { describe, expect, it } from "vitest";
import { teclaDelControl } from "./teclas";
import { interpretarPrefs } from "./prefsReproductor";

const el = (tagName: string, type = "") => ({ tagName, type }) as unknown as EventTarget;

describe("teclaDelControl", () => {
  it("un campo de texto se queda con todo", () => {
    expect(teclaDelControl("m", el("INPUT", "text"))).toBe(true);
    expect(teclaDelControl(" ", el("TEXTAREA"))).toBe(true);
  });

  it("el volumen solo se queda con las flechas", () => {
    expect(teclaDelControl("m", el("INPUT", "range"))).toBe(false);
    expect(teclaDelControl(" ", el("INPUT", "range"))).toBe(false);
    expect(teclaDelControl("ArrowLeft", el("INPUT", "range"))).toBe(true);
  });

  it("una casilla solo se queda con el espacio", () => {
    expect(teclaDelControl(" ", el("INPUT", "checkbox"))).toBe(true);
    expect(teclaDelControl("f", el("INPUT", "checkbox"))).toBe(false);
  });

  it("fuera de los controles, nada", () => {
    expect(teclaDelControl("m", el("DIV"))).toBe(false);
    expect(teclaDelControl("m", null)).toBe(false);
  });
});

describe("interpretarPrefs", () => {
  it("lee lo guardado", () => {
    expect(interpretarPrefs('{"volume":0.2,"muted":true,"rate":1.5}')).toEqual({ volume: 0.2, muted: true, rate: 1.5 });
  });

  it("lo roto, vacío o fuera de rango da el valor de fábrica", () => {
    const def = { volume: 0.5, muted: false, rate: 1 };
    expect(interpretarPrefs(null)).toEqual(def);
    expect(interpretarPrefs("{")).toEqual(def);
    expect(interpretarPrefs("null")).toEqual(def);
    expect(interpretarPrefs('{"volume":7,"muted":"no","rate":0}')).toEqual(def);
  });
});
