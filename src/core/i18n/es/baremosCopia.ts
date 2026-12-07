/** Diccionario español: baremos, clips, copia de seguridad y patrones contra tu rango. Se fusiona en orden en `core/i18n.ts`. */
const baremosCopia: Record<string, string> = {
  // ---- baremos, clips y copia de seguridad (agente integración)
  // Baremos de población: la sección "Frente a tu rango" del reproductor.
  "Versus your rank": "Frente a tu rango",
  "Players in {band} on {role}": "Jugadores de {band} en {role}",
  "All players on {role}": "Todos los jugadores de {role}",
  "Iron–Silver": "Hierro–Plata",
  "Gold–Emerald": "Oro–Esmeralda",
  "Diamond+": "Diamante+",
  "Sync with Riot to compare against your rank": "Sincroniza con Riot para compararte con tu rango",
  "No benchmarks for this game yet": "Aún no hay baremos de esta partida",
  "Couldn't load the benchmarks: {msg}": "No se han podido cargar los baremos: {msg}",
  "Strong: {strong} · Work on: {weak}": "Fuerte: {strong} · A mejorar: {weak}",
  "top {n}%": "entre el {n}% mejor",
  "bottom {n}%": "entre el {n}% peor",
  "median {v}": "mediana {v}",
  // Etiquetas de las métricas del baremo. Van por variable (`t(meta.label)`),
  // así que el detector de huecos no las ve: si se quitan, salen en inglés.
  "Gold / min": "Oro / min",
  "Damage share": "Reparto de daño",
  "Vision / min": "Visión / min",
  "Wards / min": "Centinelas / min",
  "Control wards": "Centinelas de control",
  "XP @15": "EXP @15",
  "CS @15": "CS @15",
  "Solo kills": "Asesinatos en solitario",
  "Turret damage / min": "Daño a torres / min",
  "Assists": "Asistencias",
  // Y sus nombres cortos, los del resumen de arriba.
  "kill participation": "participación",
  "damage": "daño",
  "damage share": "reparto de daño",
  "vision": "visión",
  "wards": "centinelas",
  "control wards": "centinelas de control",
  "solo kills": "asesinatos en solitario",
  "turret damage": "daño a torres",
  "assists": "asistencias",

  // ---- galerías: borrado y progreso real de subida
  "Delete clip": "Borrar recorte",
  "This clip is deleted for good. The game it came from is not touched.":
    "Este recorte se borra para siempre. La partida de la que salió no se toca.",
  "Couldn't delete the clip": "No se ha podido borrar el recorte",
  "{pct}% · {sent} of {total} MB": "{pct}% · {sent} de {total} MB",
  "Delete flagged error": "Borrar error marcado",
  "This clip and the notes on it are deleted for good.":
    "El recorte y las notas que tiene dentro se borran para siempre.",

  // ---- copia de seguridad (Ajustes)
  "Backup": "Copia de seguridad",
  "Notes, flags, stats and settings. Videos are not included.":
    "Notas, errores marcados, estadísticas y ajustes. Los vídeos no van dentro.",
  "Backup file": "Fichero de copia",
  "A single zip you can keep anywhere. Restoring it only fills in what is missing here.":
    "Un único zip que puedes guardar donde quieras. Al restaurarlo solo se rellena lo que aquí falte.",
  "Export backup…": "Exportar copia…",
  "Import backup…": "Importar copia…",
  "Restoring…": "Restaurando…",
  "Choose where to save the backup": "Elige dónde guardar la copia",
  "Pick a backup to restore": "Elige la copia que quieres restaurar",
  "Backup saved": "Copia guardada",
  "Couldn't export the backup: {msg}": "No se ha podido exportar la copia: {msg}",
  "Restore a backup": "Restaurar una copia",
  "Nothing here is overwritten: only what is missing gets filled in. Games whose video is gone are recreated without it.":
    "Aquí no se pisa nada: solo se rellena lo que falte. Las partidas cuyo vídeo ya no está se recrean sin él.",
  // Se dice "completadas: 1" y no "1 completadas" a propósito: con una sola
  // partida, la plantilla en plural chirría en los dos idiomas.
  "Backup restored. Games completed: {n} · recreated without video: {m} · skipped: {s}":
    "Copia restaurada. Partidas completadas: {n} · recreadas sin vídeo: {m} · descartadas: {s}",
  "Couldn't import the backup: {msg}": "No se ha podido importar la copia: {msg}",
  "Mirror folder": "Carpeta espejo",
  "Point this at a OneDrive or Google Drive folder and every note and stat is synced automatically.":
    "Apúntala a una carpeta de OneDrive o Google Drive y cada nota y cada estadística se sincronizan solas.",
  "Not set": "Sin configurar",
  "Turn the mirror off": "Apagar el espejo",
  "Saved summaries": "Resúmenes guardados",
  "Home, Coach and Patterns keep their totals ready and only redo them when your library changes. If a number looks out of date, recalculate them.":
    "Hoy, Coach y Patrones guardan sus totales ya calculados y solo los rehacen cuando cambia tu biblioteca. Si alguna cifra parece desfasada, recalcúlalos.",
  "Recalculate": "Recalcular",
  "Recalculating…": "Recalculando…",
  "Summaries will be recalculated": "Los resúmenes se recalcularán",
  "Clear": "Quitar",
  // Mantenimiento de la biblioteca al arrancar. Las fases llegan por variable.
  "Updating library: {phase} {done}/{total}": "Actualizando la biblioteca: {phase} {done}/{total}",
  "migration": "migración",
  "camera": "cámara",
  "impact": "impacto",
  "trail": "estela del ratón",

  // ---- volver a lanzar el asistente de primer arranque
  "First-run setup": "Asistente de primer arranque",
  "Run setup again": "Repetir la configuración",
  "Run setup": "Empezar",
  "The setup wizard opens over the app, with what you already configured inside. Nothing is deleted.":
    "El asistente se abre encima de la app, con lo que ya tengas configurado dentro. No se borra nada.",

  // ---- patrones: contra tu rango (agente patrones)
  // La tarjeta "Frente a tu rango" de Patrones: la media de percentiles de las
  // últimas veinte clasificatorias sincronizadas. Las etiquetas de las
  // métricas y los tramos ya están más arriba: las comparte con el reproductor.
  "players of your rank in your role": "jugadores de tu rango en tu puesto",
  "average percentile against players of your rank in your role":
    "percentil medio frente a los jugadores de tu rango en tu puesto",
  "Not enough synced ranked games": "Faltan clasificatorias sincronizadas",
  "Needs 1 more synced ranked game": "Falta 1 clasificatoria sincronizada",
  "Needs {n} more synced ranked games": "Faltan {n} clasificatorias sincronizadas",
  "no benchmarks came back": "no ha llegado ningún baremo",
  "mixed ranks": "rangos mezclados",
  "Mixed roles in this window, ordered for {role}":
    "Puestos mezclados en esta ventana; ordenado para {role}",
  "rank median": "mediana del rango",
  "Strongest: {a} and {b} · weakest: {c} and {d}":
    "Lo mejor: {a} y {b} · lo peor: {c} y {d}",
};

export default baremosCopia;
