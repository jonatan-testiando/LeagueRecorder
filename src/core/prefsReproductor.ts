import { useEffect, useState } from "react";

/**
 * Lo que el reproductor recuerda entre partidas y entre arranques: volumen,
 * silencio y velocidad. Vivía en el estado de cada pantalla y volvía al 50 % y
 * a 1× cada vez que se abría una partida.
 */
const CLAVE = "wl_reproductor";

export interface PrefsReproductor {
  volume: number;
  muted: boolean;
  rate: number;
}

const DEFECTO: PrefsReproductor = { volume: 0.5, muted: false, rate: 1 };

/** Lo guardado, campo a campo: un valor roto o fuera de rango da el de fábrica. */
export function interpretarPrefs(crudo: string | null): PrefsReproductor {
  let v: Partial<Record<keyof PrefsReproductor, unknown>> = {};
  try {
    v = (crudo && JSON.parse(crudo)) || {};
  } catch {
    // JSON roto: de fábrica.
  }
  const num = (x: unknown, min: number, max: number, def: number) =>
    typeof x === "number" && Number.isFinite(x) && x >= min && x <= max ? x : def;
  return {
    volume: num(v.volume, 0, 1, DEFECTO.volume),
    muted: typeof v.muted === "boolean" ? v.muted : DEFECTO.muted,
    rate: num(v.rate, 0.25, 4, DEFECTO.rate),
  };
}

function leer(): PrefsReproductor {
  try {
    return interpretarPrefs(localStorage.getItem(CLAVE));
  } catch {
    return DEFECTO;
  }
}

function guardar(parche: Partial<PrefsReproductor>) {
  try {
    localStorage.setItem(CLAVE, JSON.stringify({ ...leer(), ...parche }));
  } catch {
    // Sin almacenamiento se pierde el recuerdo, no el reproductor.
  }
}

/** Volumen y silencio, los mismos en partidas, clips y errores. */
export function useVolumen() {
  const [volume, setVolume] = useState<number>(() => leer().volume);
  const [muted, setMuted] = useState<boolean>(() => leer().muted);
  useEffect(() => guardar({ volume, muted }), [volume, muted]);
  return { volume, setVolume, muted, setMuted };
}

/** Velocidad del reproductor de partidas. */
export function useVelocidad() {
  const [rate, setRate] = useState<number>(() => leer().rate);
  useEffect(() => guardar({ rate }), [rate]);
  return [rate, setRate] as const;
}
