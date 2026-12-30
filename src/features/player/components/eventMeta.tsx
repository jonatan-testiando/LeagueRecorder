// Iconografía y clasificación de los eventos de partida: de un `MatchEvent` a su icono, color,
// etiqueta y "tono" (lo bueno o malo que fue). Vive aparte de VideoPlayer porque es una unidad
// cerrada. Los glifos se exportan para la tabla de objetivos del inspector, que habla el mismo
// vocabulario (dragón, barón, heraldo, torre) que la línea de tiempo.
//
// Los iconos son siluetas llenas y heredan `currentColor`. Los de objetivos y estructuras son los
// del historial de partidas del cliente de LoL. Antes eran insignias con degradados y
// `drop-shadow` de neón: eso los ataba a una paleta fija (57 colores escritos a mano en este
// archivo) y era el detalle que más abarataba el reproductor.

import React, { useEffect, useState } from "react";
import { MatchEvent } from "../../../types";
import { champIcon } from "../../../core/ddragon";
import { Sparkles, Flag, Trophy, FlagOff, AlertTriangle, ThumbsUp, XCircle } from "lucide-react";

export type Tone = "excellent" | "good" | "inaccuracy" | "mistake" | "throw" | "neutral";
export interface EvMeta {
  icon: React.ReactNode;
  color: string;
  label: string;
  tone: Tone;
  category: "kills" | "deaths" | "assists" | "objectives" | "structures" | "abilities" | "other";
}

// Glifos de trazo propios, para lo que no es ni combate ni objetivo.
const GlyphBase: React.FC<{ size: number; children: React.ReactNode }> = ({ size, children }) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth={1.5}
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
  >
    {children}
  </svg>
);

// Siluetas llenas en una caja de 16. Las de objetivos y estructuras son de Riot
// (`right_icons_grub.png` de rcp-fe-lol-match-history, vía CommunityDragon),
// pasadas a trazado para que tomen el color de quien las pinta y aguanten
// cualquier tamaño. El cliente no trae espadas ni calavera a este tamaño: esas
// dos son nuestras, dibujadas a juego.
const RIOT = {
  tower: "M4.47 7.78 6.12 15.38 6.3 15.5 9.8 15.46 10.1 14.63 11.55 7.8 11.18 7.98 8.27 11.44 7.91 11.6 4.82 7.98ZM7.95 0.5 4.35 4.06 4.35 4.28 4.9 4.79 4.96 5.05 3.4 5.15 3.29 5.93 3.78 6.46 8.03 9.77 12.54 6.21 12.71 5.93 12.71 5.32 12.54 5.13 11.04 5.05 11.1 4.79 11.65 4.28 11.61 4 8.17 0.56ZM7.95 2.37 8.17 2.43 9.8 4.12 9.74 4.34 8.05 5.97 7.83 5.91 6.2 4.22 6.26 4Z",
  inhib: "M7.94 4.9 4.97 7.81 4.9 8.06 7.81 11.03 8.06 11.1 11.03 8.19 11.1 7.94 8.19 4.97ZM7.18 0.52 5.78 0.81 4.5 1.35 3.27 2.18 2.15 3.29 1.37 4.46 0.81 5.78 0.52 7.23 0.54 8.97 0.81 10.22 1.37 11.54 2.4 13 3.56 14.05 5.78 15.19 7.18 15.48 9.02 15.46 10.29 15.16 11.95 14.38 13.04 13.56 14.09 12.39 15.19 10.22 15.48 8.79 15.46 7.03 15.19 5.78 14.63 4.46 13.85 3.29 12.73 2.18 11.5 1.35 10.22 0.81 8.82 0.52ZM6.98 2.67 9.13 2.69 11.01 3.5 12.5 4.99 13.33 6.96 13.33 9.04 12.5 11.01 11.01 12.5 9.04 13.33 6.96 13.33 4.99 12.5 3.5 11.01 2.67 9.04 2.67 6.96 3.5 4.99 4.99 3.5 6.04 2.94Z",
  baron: "M6.7 0.61 1.44 3.31 0.6 3.99 0.52 4.44 2.36 7.92 3.12 10.52 4.06 12.93 5.25 14.86 5.84 15.37 6.07 15.31 6.11 13.79 6.33 13.57 9.67 13.57 9.89 13.79 9.89 15.2 10.12 15.37 10.96 14.57 11.71 13.32 12.88 10.44 13.64 7.92 14.97 5.59 15.5 4.21 14.97 3.6 13.82 2.86 9.22 0.61 9.2 0.94 11.67 4.93 11.65 5.26 10.51 5.99 9.61 6.06 9.07 5.75 8.17 4.52 7.93 4.44 6.8 5.85 6.29 6.08 5.49 5.99 4.67 5.54 4.29 5.05 6.8 0.94 6.86 0.69ZM7.76 10.78 8.34 10.82 8.93 11.46 8.87 12.09 8.26 12.63 7.58 12.56 7.07 11.95 7.11 11.36ZM9.69 8.88 10.36 9.02 10.83 9.66 10.67 10.31 10.08 10.76 9.52 10.7 8.93 9.99 9.05 9.37ZM5.94 8.88 6.58 9 7.07 9.64 6.99 10.21 6.35 10.76 5.8 10.72 5.19 10.07 5.25 9.45ZM7.89 7 8.56 7.22 8.95 7.8 8.71 8.57 8.19 8.9 7.54 8.78 7.05 8.12 7.27 7.39Z",
  dragon: "M3.34 1.41 3.22 4.91 3.06 5.03 0.72 5.03 0.56 5.19 3.18 7.85 3.28 9.68 3.78 11.25 5.43 12.68 6.28 13.65 6.78 14.49 7.08 15.4 8.84 15.48 9.76 13.59 12.18 11.15 12.52 10.2 12.84 7.81 15.44 5.15 15.28 5.03 12.94 5.03 12.78 4.91 12.76 1.55 12.64 1.39 10.04 3.92 9.72 3.76 8.05 0.5 7.83 0.58 6.08 3.92 5.9 3.9ZM11.69 7.1 11.76 7.39 11.57 8.15 10.81 9.72 9.98 10.49 9.06 10.73 8.94 10.57 9 8.84ZM4.27 7.1 4.65 7.22 7 8.84 7.06 10.57 6.94 10.73 5.98 10.47 5.17 9.7 4.47 8.31Z",
  herald: "M13.86 10.92 13.68 10.99 12.79 14.24 12.89 14.51 14.08 14 15.48 12.44 15.38 12.16ZM2.18 10.9 0.66 12.12 0.5 12.4 1.94 14.02 3.09 14.51 3.21 14.27 2.5 11.45ZM7.91 7.16 7.1 8.58 7.06 8.92 7.79 10.4 8.03 10.54 8.68 9.49 8.92 8.68 8.19 7.26ZM4.83 1.51 3.37 2.81 2.1 4.73 1.41 6.96 1.39 8.74 3.05 9.63 4.31 11.8 5.76 13.05 7.48 13.58 8.7 13.56 9.69 13.31 10.64 12.79 11.47 12.06 12.95 9.63 14.61 8.74 14.61 7.16 14.12 5.24 12.93 3.19 12.02 2.18 11.07 1.49 10.97 1.69 11.29 3.78 10.93 4.89 10.72 4.93 9.87 4.41 8.96 4.18 7.46 4.12 6.15 4.39 5.1 4.91 4.93 4.69 4.73 3.76 4.99 1.49ZM6.45 6.25 7.52 5.99 8.66 6.01 9.47 6.23 10.36 6.86 10.78 7.65 10.82 8.72 10.34 10.03 9.55 11.01 8.52 11.65 7.71 11.71 6.92 11.39 6.11 10.68 5.4 9.51 5.16 8.6 5.2 7.71 5.62 6.88Z",
  grubs: "M15.42 8.22 11.84 11.7 11.28 13.73 10.12 15.45 10.49 15.47 11.88 15.02 12.8 14.45 13.52 13.77 13.64 12.32 13.92 11.7 14.5 11.11 15.48 10.72ZM0.58 8.22 0.52 10.72 1.48 11.09 2.08 11.7 2.36 12.32 2.46 13.75 3.12 14.43 3.96 14.98 5.31 15.43 5.88 15.47 5.9 15.26 5.21 14.4 4.51 13.14 4.16 11.7ZM7.95 0.51 6.03 1.49 4.53 2.93 3.16 5.09 2.42 7.04 5.12 9.82 5.68 11.72 6.88 13.42 7.05 13.3 7.07 10.89 7.27 10.84 8.01 11.62 8.85 10.82 8.95 13.3 9.09 13.44 10.32 11.72 10.88 9.82 13.45 7.26 13.58 6.87 12.64 4.66 11.24 2.66 9.55 1.23ZM7.83 7.06 8.44 7.18 8.95 7.84 8.73 8.59 8.17 8.96 7.5 8.8 7.05 8.18 7.21 7.51ZM10.65 6.12 11.26 6.24 11.76 6.9 11.55 7.65 10.98 8.02 10.32 7.86 9.87 7.24 10.02 6.57ZM5.02 6.12 5.62 6.24 6.13 6.9 5.92 7.65 5.35 8.02 4.69 7.86 4.24 7.24 4.39 6.57ZM9.71 3.31 10.32 3.42 10.83 4.09 10.61 4.83 10.04 5.2 9.38 5.05 8.93 4.42 9.09 3.76ZM5.96 3.31 6.56 3.42 7.07 4.09 6.86 4.83 6.29 5.2 5.62 5.05 5.17 4.42 5.33 3.76Z",
  atakhan: "M7.94 0.89 4.43 3.31 2.81 3.38 1.61 3.98 0.61 5.42 0.5 6.73 0.61 7.38 1.39 8.6 1.3 9 0.7 9.42 0.66 9.67 2.03 10.71 2.77 12.38 3.81 13.58 5.86 14.76 6.88 15.04 8.23 15.11 9.26 15.02 10.68 14.53 11.88 13.8 13.03 12.64 13.99 10.64 15.34 9.62 15.19 9.33 14.5 8.89 14.48 8.67 15.46 7.11 15.5 5.87 15.19 5.07 14.3 3.93 13.12 3.38 11.57 3.31ZM7.9 4.4 8.21 4.47 10.7 7.2 10.68 7.58 9.88 8.31 9.77 8.64 11.88 10.11 12.08 10.42 11.83 10.78 9.34 12.51 8.86 12.07 8.5 11.31 8.08 11.11 7.61 11.16 6.94 12.33 6.48 12.47 3.81 10.49 3.97 10.2 6.08 8.73 6.1 8.36 5.21 7.53 5.17 7.27Z",
};

const Silueta: React.FC<{ size: number; d: string }> = ({ size, d }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="currentColor" fillRule="evenodd" aria-hidden="true">
    <path d={d} />
  </svg>
);

// Una espada en vertical; cruzadas son dos, a 45° cada una.
const ESPADA = "M8-.8 9.4 1V9.8h1.9v1.7H9v2.7a1 1 0 0 1-2 0v-2.7H4.7V9.8h1.9V1Z";
const Espadas: React.FC = () => (
  <>
    <path d={ESPADA} transform="rotate(45 8 8)" />
    <path d={ESPADA} transform="rotate(-45 8 8)" />
  </>
);

/** Espadas cruzadas. */
export const IconKill: React.FC<{ size?: number }> = ({ size = 18 }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
    <Espadas />
  </svg>
);

/** Calavera. */
export const IconDeath: React.FC<{ size?: number }> = ({ size = 18 }) => (
  <Silueta
    size={size}
    d="M8 1.5a6 6 0 0 0-6 6c0 2 1 3.3 2.3 4.1V14.5h2V13h1v1.5h1.4V13h1v1.5h2v-2.9C13 10.8 14 9.5 14 7.5a6 6 0 0 0-6-6ZM5.6 6.2a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2Zm4.8 0a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2Z"
  />
);

/** Las espadas dentro de un aro: participaste sin rematar. Es la misma imagen
 *  que la chapa hueca de la línea de tiempo. */
export const IconAssist: React.FC<{ size?: number }> = ({ size = 18 }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
    <circle cx="8" cy="8" r="7.25" fill="none" stroke="currentColor" strokeWidth={1.3} />
    <g transform="translate(8 8) scale(0.62) translate(-8 -8)">
      <Espadas />
    </g>
  </svg>
);

/** Dragón. */
export const IconDragon: React.FC<{ size?: number }> = ({ size = 18 }) => (
  <Silueta size={size} d={RIOT.dragon} />
);

/** Barón. */
export const IconBaron: React.FC<{ size?: number }> = ({ size = 18 }) => (
  <Silueta size={size} d={RIOT.baron} />
);

/** Heraldo. */
export const IconHerald: React.FC<{ size?: number }> = ({ size = 18 }) => (
  <Silueta size={size} d={RIOT.herald} />
);

/** Larvas del Vacío. */
export const IconGrubs: React.FC<{ size?: number }> = ({ size = 18 }) => (
  <Silueta size={size} d={RIOT.grubs} />
);

/** Atakhan. */
export const IconAtakhan: React.FC<{ size?: number }> = ({ size = 18 }) => (
  <Silueta size={size} d={RIOT.atakhan} />
);

/** Torreta. */
export const IconTower: React.FC<{ size?: number }> = ({ size = 18 }) => (
  <Silueta size={size} d={RIOT.tower} />
);

/** Inhibidor. */
export const IconInhib: React.FC<{ size?: number }> = ({ size = 18 }) => (
  <Silueta size={size} d={RIOT.inhib} />
);

/** Definitiva (R): el destello. */
export const IconUltimate: React.FC<{ size?: number }> = ({ size = 18 }) => (
  <GlyphBase size={size}>
    <path d="M8 1.8 9.4 6.6 14.2 8 9.4 9.4 8 14.2 6.6 9.4 1.8 8 6.6 6.6Z" />
  </GlyphBase>
);

/** Rombo: hallazgo del analizador. Es la única forma que no es un círculo en
 *  la línea de tiempo, así que se distingue sin depender solo del violeta. */
export const IconFinding: React.FC<{ size?: number }> = ({ size = 18 }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden="true">
    <path
      d="M8 2 14 8 8 14 2 8Z"
      fill="color-mix(in srgb, currentColor 30%, transparent)"
      stroke="currentColor"
      strokeWidth={1.5}
      strokeLinejoin="round"
    />
  </svg>
);

// Un tinte por trabajo. Los objetivos (dragón, barón, heraldo) comparten el oro
// a propósito: son la misma categoría de suceso y se distinguen por el glifo.
// El violeta es SOLO del analizador (hallazgos): las definitivas lo usaban y en
// la línea de tiempo se confundían con un hallazgo.
const C_ALLY = "var(--win)";
const C_ENEMY = "var(--loss)";
const C_OBJECTIVE = "var(--brand)";
const C_STRUCTURE = "var(--cool)";
const C_ABILITY = "var(--muted)";
const C_NEUTRAL = "var(--faint)";

const objTone = (s?: string): Tone => (s === "ally" ? "excellent" : s === "enemy" ? "mistake" : "neutral");
const structTone = (s?: string): Tone => (s === "ally" ? "mistake" : s === "enemy" ? "good" : "neutral");
const objColor = (s: string | undefined, base: string) => (s === "enemy" ? C_ENEMY : base);
const structColor = (s?: string) => (s === "ally" ? C_ENEMY : C_STRUCTURE);

/** `iconSize` lo fija quien pinta: la línea de tiempo usa marcadores más pequeños. */
export function eventMeta(ev: MatchEvent, iconSize: number = 18): EvMeta {
  const size = iconSize;
  switch (ev.type) {
    case "ChampionKill":
      if (ev.subtype === "kill")
        return { icon: <IconKill size={size} />, color: C_ALLY, label: "Kill", tone: "good", category: "kills" };
      if (ev.subtype === "death")
        return { icon: <IconDeath size={size} />, color: C_ENEMY, label: "Death", tone: "mistake", category: "deaths" };
      return { icon: <IconAssist size={size} />, color: C_ALLY, label: "Assist", tone: "good", category: "assists" };
    case "Multikill":
      return { icon: <IconKill size={size} />, color: C_OBJECTIVE, label: "Multi Kill", tone: "excellent", category: "kills" };
    case "FirstBlood":
      return { icon: <IconKill size={size} />, color: C_ALLY, label: "First Blood", tone: "excellent", category: "kills" };
    case "DragonKill":
      return { icon: <IconDragon size={size} />, color: objColor(ev.subtype, C_OBJECTIVE), label: "Dragon", tone: objTone(ev.subtype), category: "objectives" };
    case "BaronKill":
      return { icon: <IconBaron size={size} />, color: objColor(ev.subtype, C_OBJECTIVE), label: "Baron", tone: objTone(ev.subtype), category: "objectives" };
    case "HeraldKill":
      return { icon: <IconHerald size={size} />, color: objColor(ev.subtype, C_OBJECTIVE), label: "Herald", tone: objTone(ev.subtype), category: "objectives" };
    case "HordeKill":
      return { icon: <IconGrubs size={size} />, color: objColor(ev.subtype, C_OBJECTIVE), label: "Void Grubs", tone: objTone(ev.subtype), category: "objectives" };
    case "TowerKill":
      // Una placa es oro, no una torre caída: neutra, y fuera de la tira (ver `sideOfEvent`).
      if (ev.subtype === "plate")
        return { icon: <IconTower size={size} />, color: C_NEUTRAL, label: "Plate", tone: "neutral", category: "structures" };
      return { icon: <IconTower size={size} />, color: structColor(ev.subtype), label: "Tower", tone: structTone(ev.subtype), category: "structures" };
    case "InhibKill":
      return { icon: <IconInhib size={size} />, color: structColor(ev.subtype), label: "Inhibitor", tone: structTone(ev.subtype), category: "structures" };
    case "Ultimate":
      return { icon: <IconUltimate size={size} />, color: C_ABILITY, label: "Ultimate (R)", tone: "neutral", category: "abilities" };
    case "GameStart":
      return { icon: <Flag size={size} />, color: C_NEUTRAL, label: "Game Start", tone: "neutral", category: "other" };
    case "GameEnd":
      return ev.subtype === "win"
        ? { icon: <Trophy size={size} />, color: C_ALLY, label: "Victory", tone: "excellent", category: "other" }
        : ev.subtype === "lose"
        ? { icon: <FlagOff size={size} />, color: C_ENEMY, label: "Defeat", tone: "throw", category: "other" }
        : { icon: <Flag size={size} />, color: C_NEUTRAL, label: "Game End", tone: "neutral", category: "other" };
    default:
      return { icon: <Sparkles size={size} />, color: C_NEUTRAL, label: ev.type, tone: "neutral", category: "other" };
  }
}

/**
 * Marca de la línea de tiempo (Figma, Componentes · «Marca de línea de
 * tiempo»): una forma de 8-10 px por TIPO y un tinte por trabajo. Sustituye a
 * los retratos de 20 px, que se pisaban en cualquier pelea; el retrato sale
 * ahora en la etiqueta al pasar por encima.
 *
 * - `dot`: círculo lleno, suceso de combate (kill, muerte).
 * - `ring`: círculo hueco, asistencia: participaste sin rematar.
 * - `diamond`: rombo, objetivo o estructura (y, en violeta, hallazgo).
 * - `pip`: punto pequeño, lo que no es ni combate ni objetivo (definitivas).
 *
 * El tono sale del mismo color que `eventMeta`, para que la marca y la fila
 * de la lista digan lo mismo.
 */
export type MarkTone = "win" | "loss" | "brand" | "flag" | "neutral";
export type MarkShape = "dot" | "ring" | "diamond" | "pip";

const toneOfColor = (color: string): MarkTone =>
  color === C_ALLY || color === C_STRUCTURE
    ? "win"
    : color === C_ENEMY
      ? "loss"
      : color === C_OBJECTIVE
        ? "brand"
        : "neutral";

export function markOf(ev: MatchEvent): { shape: MarkShape; tone: MarkTone } {
  const meta = eventMeta(ev, 12);
  const tone = toneOfColor(meta.color);
  switch (meta.category) {
    case "objectives":
    case "structures":
      return { shape: "diamond", tone };
    case "assists":
      return { shape: "ring", tone };
    case "kills":
    case "deaths":
      return { shape: "dot", tone };
    default:
      return { shape: "pip", tone };
  }
}

/**
 * De qué lado cae un suceso en la línea de tiempo «a favor / en contra», o
 * `null` si no va en ninguno. El color del suceso ya dice de quién fue: un
 * objetivo del rival y una torre tuya caída son rojos; los tuyos, azules u oro.
 * Las definitivas, las placas y el resto de neutros no son ni a favor ni en
 * contra: se quedan fuera, como el inicio y el final de la partida. Hoy cuenta
 * con esto los sucesos que enseña el reproductor.
 */
export function sideOfEvent(ev: MatchEvent): "for" | "against" | null {
  if (ev.subtype === "plate") return null;
  switch (eventMeta(ev, 11).category) {
    case "kills":
    case "assists":
      return "for";
    case "deaths":
      return "against";
    case "objectives":
    case "structures":
      return markOf(ev).tone === "loss" ? "against" : "for";
    default:
      return null;
  }
}

/**
 * `text` es la cadena inglesa, que es la clave de i18n: quien la pinta la pasa
 * por `t()`. Se quedo sin traducir hasta que se vio en pantalla — una columna
 * de palabras en ingles en una interfaz en espanol.
 *
 * El oro ya no es de ningún tono: es la acción de la pantalla. Un «Error» en
 * oro se leía como un botón; ahora lo malo es rojo y lo bueno jade, como en la
 * línea de tiempo.
 */
export function toneLabelAndIcon(tone: Tone) {
  switch (tone) {
    case "excellent": return { text: "Excellent", color: "var(--win)", icon: <Sparkles size={12} fill="currentColor" /> };
    case "good": return { text: "Good", color: "var(--win)", icon: <ThumbsUp size={12} fill="currentColor" /> };
    case "inaccuracy": return { text: "Inaccuracy", color: "var(--muted)", icon: <AlertTriangle size={12} fill="currentColor" /> };
    case "mistake": return { text: "Mistake", color: "var(--loss)", icon: <AlertTriangle size={12} fill="currentColor" /> };
    case "throw": return { text: "Throw", color: "var(--loss)", icon: <XCircle size={12} fill="currentColor" /> };
    default: return { text: "Info", color: "var(--faint)", icon: <div style={{width:8,height:8,borderRadius:4,background:"currentColor"}}/> };
  }
}

/**
 * Retrato de un campeón para las marcas de la línea de tiempo, con la vuelta al
 * icono si el fichero no está. Los 174 retratos viajan con la app
 * (`public/champions`), así que casi nunca falla; cuando falla (un campeón
 * nuevo, un nombre raro) se ve el glifo del suceso y no un hueco.
 */
export const ChampFace: React.FC<{
  champion: string;
  size: number;
  fallback: React.ReactNode;
  style?: React.CSSProperties;
  className?: string;
}> = ({ champion, size, fallback, style, className }) => {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [champion]);
  if (failed) return <>{fallback}</>;
  return (
    <img
      src={champIcon(champion)}
      alt=""
      width={size}
      height={size}
      className={className}
      style={style}
      draggable={false}
      onError={() => setFailed(true)}
    />
  );
};
