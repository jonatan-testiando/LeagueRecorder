import { describe, expect, it } from "vitest";
import { LANGUAGES, translate } from "./i18n";

// Comportamiento observable de `translate`. El diccionario español vive repartido
// en `core/i18n/es/*`; estos casos fijan que la fusión sigue dando lo mismo.
describe("translate", () => {
  it("traduce claves de distintas partes del diccionario al español", () => {
    expect(translate("Plate", "es")).toBe("Placa");
    expect(translate("Region", "es")).toBe("Región");
    expect(translate("It needs the video and Riot's data.", "es")).toBe(
      "Hace falta el vídeo y los datos de Riot."
    );
  });

  it("devuelve la propia clave si no hay traducción", () => {
    expect(translate("No such key in the dictionary", "es")).toBe(
      "No such key in the dictionary"
    );
  });

  it("en inglés devuelve la clave tal cual", () => {
    expect(translate("Plate", "en")).toBe("Plate");
    expect(translate("Region", "en")).toBe("Region");
  });

  it("interpola variables en los dos idiomas", () => {
    expect(translate("Update error: {msg}", "es", { msg: "boom" })).toBe(
      "Error al actualizar: boom"
    );
    expect(translate("Update error: {msg}", "en", { msg: "boom" })).toBe(
      "Update error: boom"
    );
  });

  it("en español separa el % de la cifra con espacio duro", () => {
    expect(translate("camps waiting {p}%", "es", { p: 40 })).toBe(
      "campamentos esperando 40\u00a0%"
    );
    expect(translate("camps waiting {p}%", "en", { p: 40 })).toBe(
      "camps waiting 40%"
    );
  });

  it("expone los idiomas disponibles", () => {
    expect(LANGUAGES).toEqual([
      { code: "en", label: "English" },
      { code: "es", label: "Español" },
    ]);
  });
});
