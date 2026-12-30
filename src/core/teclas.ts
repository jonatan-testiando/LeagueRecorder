/** Tipos de <input> en los que NO se escribe. */
const SIN_TEXTO = new Set(["range", "checkbox", "radio", "button", "submit", "reset", "color", "file"]);

const FLECHAS = new Set(["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown"]);

/**
 * ¿Esta tecla es del control que tiene el foco y no de los atajos del
 * reproductor?
 *
 * En un campo de texto, todas. En un deslizador, solo las que lo mueven; en una
 * casilla, el espacio. Antes cualquier <input> se quedaba con todo, y tocar el
 * volumen dejaba mudos los atajos hasta pulsar en otra parte.
 */
export function teclaDelControl(key: string, target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el || !el.tagName) return false;
  if (el.tagName === "TEXTAREA" || el.tagName === "SELECT" || el.isContentEditable) return true;
  if (el.tagName !== "INPUT") return false;
  const tipo = (el as HTMLInputElement).type;
  if (!SIN_TEXTO.has(tipo)) return true;
  if (tipo === "range") return FLECHAS.has(key);
  if (tipo === "radio") return key === " " || FLECHAS.has(key);
  return key === " " || key === "Enter";
}

/**
 * El volumen cogido con el ratón suelta el foco al soltarlo: si no, las flechas
 * seguirían moviendo el volumen en vez del vídeo. Con el teclado no pasa nada:
 * quien llega con el tabulador lo sigue moviendo con las flechas.
 */
export function soltarFocoAlSoltar(e: { currentTarget: HTMLElement }): void {
  const el = e.currentTarget;
  window.addEventListener("pointerup", () => el.blur(), { once: true });
}
