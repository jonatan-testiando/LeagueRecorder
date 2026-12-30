import { useSyncExternalStore } from "react";

const suscribir = (cb: () => void) => {
  document.addEventListener("fullscreenchange", cb);
  return () => document.removeEventListener("fullscreenchange", cb);
};

/**
 * El nodo que está a pantalla completa, o null.
 *
 * A pantalla completa el navegador solo pinta ese nodo y lo que cuelga de él:
 * un diálogo, un aviso o un menú montado fuera existe, se lleva el teclado y no
 * se ve. Quien flote por encima de todo se pinta aquí dentro cuando lo hay.
 */
export function usePantallaCompleta(): Element | null {
  return useSyncExternalStore(suscribir, () => document.fullscreenElement);
}
