import React, { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { MoreHorizontal } from "lucide-react";

/**
 * Botón «···» con las acciones que no merecen un botón a la vista: las raras y
 * las que borran.
 *
 * Patrón de menú (WAI-ARIA): al abrirlo, el foco entra en la primera acción;
 * ↑ ↓ Inicio Fin mueven, Intro o Espacio ejecutan, Esc cierra y devuelve el
 * foco al botón, Tab cierra. Va en un portal a `body`, con el aspecto del menú
 * de `Select`: dentro de un panel con overflow se recortaba.
 */
export interface MenuItem {
  label: string;
  icon?: React.ReactNode;
  onSelect: () => void;
  /** Borra algo: en rojo. */
  danger?: boolean;
  /** Tecla que hace lo mismo sin abrir el menú, ya traducida. */
  keys?: string;
}

const EXIT_MS = 100;
const GAP = 4;

export const Menu: React.FC<{ label: string; items: MenuItem[]; className?: string }> = ({ label, items, className = "" }) => {
  const id = useId();
  const btnRef = useRef<HTMLButtonElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ right: number; top?: number; bottom?: number } | null>(null);
  const [closing, setClosing] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  const open = pos !== null && !closing;

  const abrir = () => {
    const r = btnRef.current!.getBoundingClientRect();
    const alto = items.length * 32 + 8;
    const right = window.innerWidth - r.right;
    window.clearTimeout(timer.current);
    setClosing(false);
    setPos(
      window.innerHeight - r.bottom - GAP - 8 < alto
        ? { right, bottom: window.innerHeight - r.top + GAP }
        : { right, top: r.bottom + GAP }
    );
  };
  const cerrar = useCallback((devolverFoco = false) => {
    setClosing(true);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => { setPos(null); setClosing(false); }, EXIT_MS);
    if (devolverFoco) btnRef.current?.focus();
  }, []);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  const opciones = () => Array.from(listRef.current?.querySelectorAll<HTMLElement>("[role=menuitem]") ?? []);
  useLayoutEffect(() => {
    if (pos) opciones()[0]?.focus();
  }, [pos]);

  // Un clic fuera, o la ventana moviéndose debajo, lo cierran.
  useEffect(() => {
    if (!open) return;
    const fuera = (e: PointerEvent) => {
      const n = e.target as Node;
      if (!btnRef.current?.contains(n) && !listRef.current?.contains(n)) cerrar();
    };
    const mueve = () => cerrar();
    document.addEventListener("pointerdown", fuera, true);
    window.addEventListener("resize", mueve);
    window.addEventListener("scroll", mueve, true);
    return () => {
      document.removeEventListener("pointerdown", fuera, true);
      window.removeEventListener("resize", mueve);
      window.removeEventListener("scroll", mueve, true);
    };
  }, [open, cerrar]);

  const onKeyDown = (e: React.KeyboardEvent) => {
    // Nada de lo que se pulsa aquí llega a los atajos de la pantalla (Intro
    // abre la partida, Supr la borra).
    e.stopPropagation();
    if (e.key === "Tab") return cerrar();
    const o = opciones();
    const i = o.indexOf(document.activeElement as HTMLElement);
    const destino =
      e.key === "ArrowDown" ? (i + 1) % o.length
      : e.key === "ArrowUp" ? (i - 1 + o.length) % o.length
      : e.key === "Home" ? 0
      : e.key === "End" ? o.length - 1
      : -1;
    if (destino >= 0) { e.preventDefault(); o[destino]?.focus(); }
    else if (e.key === "Escape") { e.preventDefault(); cerrar(true); }
  };

  return (
    <>
      <button
        ref={btnRef}
        type="button"
        className={`btn btn--ghost btn--sm ${className}`.trim()}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        aria-label={label}
        title={label}
        onClick={() => (open ? cerrar() : abrir())}
        onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") e.stopPropagation(); }}
      >
        <MoreHorizontal size={16} aria-hidden="true" />
      </button>
      {pos &&
        createPortal(
          <div
            ref={listRef}
            id={id}
            role="menu"
            aria-label={label}
            className="select-menu select-menu--right"
            data-up={pos.bottom != null ? "" : undefined}
            data-closing={closing ? "" : undefined}
            style={pos}
            onKeyDown={onKeyDown}
          >
            {items.map((it) => (
              <button
                key={it.label}
                type="button"
                role="menuitem"
                tabIndex={-1}
                className={`select-menu__opt select-menu__act${it.danger ? " select-menu__act--danger" : ""}`}
                onClick={() => { cerrar(true); it.onSelect(); }}
              >
                {it.icon}
                <span className="select-menu__label">{it.label}</span>
                {it.keys && <kbd className="u-kbd">{it.keys}</kbd>}
              </button>
            ))}
          </div>,
          document.body
        )}
    </>
  );
};
