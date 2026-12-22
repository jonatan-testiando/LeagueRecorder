import React from "react";

/**
 * Icono de posición del cliente de LoL: los trazados originales de Riot
 * (`position-*.svg` de rcp-fe-lol-static-assets, vía CommunityDragon), teñidos
 * con el color de la interfaz en vez de su oro. Es vocabulario que un jugador
 * lee sin aprender.
 *
 * Acepta los nombres de Riot ("TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY")
 * y los alias habituales ("mid", "adc", "support", "jg"…), en cualquier caja.
 */
export type Position = "TOP" | "JUNGLE" | "MIDDLE" | "BOTTOM" | "UTILITY";

const ALIASES: Record<string, Position> = {
  top: "TOP",
  jungle: "JUNGLE", jg: "JUNGLE", jungla: "JUNGLE",
  middle: "MIDDLE", mid: "MIDDLE",
  bottom: "BOTTOM", bot: "BOTTOM", adc: "BOTTOM", carry: "BOTTOM",
  utility: "UTILITY", support: "UTILITY", sup: "UTILITY", supp: "UTILITY", soporte: "UTILITY",
};

export function normalizePosition(p?: string | null): Position | null {
  if (!p) return null;
  return ALIASES[p.trim().toLowerCase()] ?? null;
}

/** Nombre corto en inglés (clave de i18n): "Top", "Jungle", "Mid", "ADC", "Support". */
export const POSITION_LABEL: Record<Position, string> = {
  TOP: "Top",
  JUNGLE: "Jungle",
  MIDDLE: "Mid",
  BOTTOM: "ADC",
  UTILITY: "Support",
};

/** `on`: la calle que toca. `map`: el resto del mapa, atenuado. */
const GLYPHS: Record<Position, { on: string; map?: string }> = {
  TOP: {
    on: "M4 4 4.003 28.045 9 23 9 9 23 9 28.045 4.003 4 4Z",
    map: "M21,14H14v7h7V14Zm5-3V26L11.014,26l-4,4H30V7.016Z",
  },
  JUNGLE: {
    on: "M25,3c-2.128,3.3-5.147,6.851-6.966,11.469A42.373,42.373,0,0,1,20,20a27.7,27.7,0,0,1,1-3C21,12.023,22.856,8.277,25,3ZM13,20c-1.488-4.487-4.76-6.966-9-9,3.868,3.136,4.422,7.52,5,12l3.743,3.312C14.215,27.917,16.527,30.451,17,31c4.555-9.445-3.366-20.8-8-28C11.67,9.573,13.717,13.342,13,20Zm8,5a15.271,15.271,0,0,1,0,2l4-4c0.578-4.48,1.132-8.864,5-12C24.712,13.537,22.134,18.854,21,25Z",
  },
  MIDDLE: {
    on: "M25 4 4 25 4 30 9 30 30 9 30 4 25 4Z",
    map: "M30,12.968l-4.008,4L26,26H17l-4,4H30ZM16.979,8L21,4H4V20.977L8,17,8,8h8.981Z",
  },
  BOTTOM: {
    on: "M29.997 5.955 25 11 25 25 11 25 5.955 29.997 30 30 29.997 5.955Z",
    map: "M13,20h7V13H13v7ZM4,4V26.984l3.955-4L8,8,22.986,8l4-4H4Z",
  },
  UTILITY: {
    on: "M26,13c3.535,0,8-4,8-4H23l-3,3,2,7,5-2-3-4h2ZM22,5L20.827,3H13.062L12,5l5,6Zm-5,9-1-1L13,28l4,3,4-3L18,13ZM11,9H0s4.465,4,8,4h2L7,17l5,2,2-7Z",
  },
};

interface Props {
  position: string | null | undefined;
  size?: number;
  /** Color de la calle resaltada. El resto del mapa va al 40 % del mismo color. */
  color?: string;
  title?: string;
}

export const PositionIcon: React.FC<Props> = ({ position, size = 16, color = "currentColor", title }) => {
  const pos = normalizePosition(position);
  if (!pos) return null;
  const { on, map } = GLYPHS[pos];
  return (
    <svg
      width={size}
      height={size}
      // La caja original (34) deja 4 de aire en las calles: se recorta para que
      // llenen el tamaño pedido. Las alas de soporte sí llegan a los bordes.
      viewBox={pos === "UTILITY" ? "0 0 34 34" : "3 3 28 28"}
      fill={color}
      fillRule="evenodd"
      role={title ? "img" : undefined}
      aria-label={title}
      aria-hidden={title ? undefined : true}
      style={{ flexShrink: 0 }}
    >
      {map && <path d={map} opacity={0.4} />}
      <path d={on} />
    </svg>
  );
};
