/** Diccionario español: reproductor (restos en duro), quiz de awareness y metrónomo. Se fusiona en orden en `core/i18n.ts`. */
const reproductorQuiz: Record<string, string> = {
  // ------------------------------------------- reproductor (restos en duro)
  "Average APM": "APM medio",
  "Scanning {pct}%": "Escaneando {pct}%",
  "blind": "sin mirar",
  "No notes yet. Write one below and it anchors to the current minute of the video.":
    "Aún no hay notas. Escribe una abajo y se anclará al minuto actual del vídeo.",
  "Delete note": "Eliminar nota",
  "Note this moment…": "Comenta este momento…",
  "Export video clip": "Exportar clip de vídeo",
  "Write a note about this mistake…": "Escribe una nota sobre este error…",
  "Exporting…": "Exportando…",
  "Export clip": "Exportar clip",
  "Export error": "Exportar error",
  "No events recorded in this game.": "No hay eventos registrados en esta partida.",

  // ------------------------------------------- quiz de awareness y metrónomo
  "Checks / min": "Miradas / min",
  "Longest blind gap": "Mayor hueco sin mirar",
  "Total": "Total",
  "Split": "Reparto",
  "You actually knew what your team was doing.":
    "Sabías de verdad qué estaba haciendo tu equipo.",
  "Half the information reached you. That is the gap to close.":
    "Te llegó la mitad de la información. Ese es el hueco a cerrar.",
  "You were pressing keys without reading. This is the real starting point.":
    "Pulsabas teclas sin leer. Este es el punto de partida real.",
  "no answer": "sin respuesta",
  "right answer": "correcta",
  "New questions from this game": "Preguntas nuevas de esta partida",
  "No looking anything up. If you do not remember, guess — a wrong answer is the measurement, not a failure.":
    "Sin mirar nada. Si no te acuerdas, adivina — una respuesta errónea es la medición, no un fracaso.",
  "Submit": "Corregir",
  "Play a game with Wardline running. It samples the live game state so it can ask you afterwards what you actually knew.":
    "Juega una partida con Wardline abierto. Muestrea el estado en vivo para poder preguntarte después qué sabías de verdad.",
  "checks/min": "miradas/min",
  "metronome": "metrónomo",
  "last quiz": "último quiz",
  "Metronome prompts you answered in time": "Avisos del metrónomo respondidos a tiempo",
  "Retake": "Repetir",
  "Take quiz": "Hacer el quiz",
  "missed": "fallado",
  // Igual en ambos idiomas; la entrada existe para que la auditoría
  // (tools/i18n_huecos.py) no lo liste como hueco.
  "No": "No",
};

export default reproductorQuiz;
