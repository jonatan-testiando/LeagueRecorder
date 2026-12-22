import React, { createContext, useContext } from "react";
import { createPortal } from "react-dom";
import { ArrowLeft } from "lucide-react";
import { useT } from "../core/LanguageProvider";
import { useNavigate } from "../core/navegar";
import { originOf, setNavOrigin } from "../core/navOrigin";

/**
 * El hueco de la barra de título donde cada pantalla pinta su título (piel A).
 * Lo da `App` y lo rellena cada pantalla con `ScreenTitle`: así el título no
 * gasta una fila propia encima del contenido.
 */
export const TitleSlotContext = createContext<HTMLElement | null>(null);

/**
 * Si la pantalla que pinta el título es la visible. `App` mantiene montadas las
 * pantallas ya visitadas (solo las oculta), así que sin esto todas pintarían su
 * título a la vez en la barra.
 */
export const PanelActiveContext = createContext(true);

/** Una pantalla del raíl: su ruta y su nombre, sin traducir. */
export interface ScreenTab {
  path: string;
  label: string;
}

/**
 * Las pantallas que comparten botón en el raíl (Clips y Errores). Se ven todas
 * en el título, la actual encendida, y desde ahí se cambia de una a otra: así
 * no hace falta otra fila de pestañas.
 */
export const ScreenTabsContext = createContext<ScreenTab[] | null>(null);

/**
 * La vuelta de una pantalla de detalle (una partida, un clip, un error). Solo
 * la flecha: con el nombre de la lista escrito, a 1.440 px ya se cortaba en
 * «Bibliote…» y le quitaba el sitio a lo que estás viendo.
 */
export const CrumbBack: React.FC<{ to: string; onClick: () => void; keys?: string }> = ({ to, onClick, keys }) => {
  const t = useT();
  const texto = t("Back to {place}", { place: to });
  return (
    <button
      type="button"
      className="crumb__back"
      onClick={onClick}
      aria-label={texto}
      aria-keyshortcuts={keys === "Esc" ? "Escape" : undefined}
      title={keys ? `${texto} (${keys})` : texto}
    >
      <ArrowLeft size={18} aria-hidden="true" />
    </button>
  );
};

/**
 * Título y subtítulo de la pantalla, pintados en la barra de título. Se funde
 * con la pantalla (los mismos 120 ms del cambio de sección) para no llegar
 * antes que ella. `children` son controles pequeños que van junto al título.
 */
export const ScreenTitle: React.FC<{
  title: React.ReactNode;
  sub?: React.ReactNode;
  children?: React.ReactNode;
  /**
   * La pantalla se centra en una columna y el título se alinea con su borde,
   * no con el raíl: «content» en --content-max (pantallas de datos), «wide» en
   * --content-wide (Biblioteca), «form» en --form-max (Ajustes, Entrenamiento,
   * Análisis).
   */
  align?: "content" | "wide" | "form";
}> = ({ title, sub, children, align }) => {
  const slot = useContext(TitleSlotContext);
  const active = useContext(PanelActiveContext);
  const hermanas = useContext(ScreenTabsContext);
  const navigate = useNavigate();
  const t = useT();
  if (!slot || !active) return null;
  // Dentro de un detalle el título es la miga (un nodo), no el nombre de la
  // pantalla: ahí no hay hermanas a las que ir.
  const enTira = hermanas !== null && typeof title === "string";
  // Las hermanas comparten borde: con el de cada una, la tira daría un salto
  // bajo el ratón al cambiar entre una pantalla ancha y otra estrecha.
  const borde = enTira ? "content" : align;
  return createPortal(
    // El fundido de entrada (0,4 → 1 en 120 ms) es CSS (`.screen-title`):
    // antes era framer-motion solo para esto.
    <div className={borde ? `screen-title screen-title--${borde}` : "screen-title"}>
      <div className="screen-title__txt">
        {enTira ? (
          hermanas.map((h) =>
            t(h.label) === title ? (
              <h1 key={h.path} className="screen-title__h1">{title}</h1>
            ) : (
              <button
                key={h.path}
                type="button"
                className="screen-title__h1 screen-title__sib"
                onClick={(e) => { setNavOrigin(originOf(e)); navigate(h.path); }}
              >
                {t(h.label)}
              </button>
            )
          )
        ) : (
          <h1 className="screen-title__h1">{title}</h1>
        )}
        {sub && <p className="screen-title__sub">{sub}</p>}
      </div>
      {children && <div className="screen-title__extra">{children}</div>}
    </div>,
    slot,
  );
};

/**
 * Apaga el título de lo que lleva dentro aunque su pantalla sea la visible: la
 * Biblioteca sigue montada (oculta) bajo el reproductor, y el título de la
 * barra es entonces el de la partida.
 */
export const TitleOff: React.FC<{ off: boolean; children: React.ReactNode }> = ({ off, children }) => {
  const active = useContext(PanelActiveContext);
  return <PanelActiveContext.Provider value={active && !off}>{children}</PanelActiveContext.Provider>;
};
