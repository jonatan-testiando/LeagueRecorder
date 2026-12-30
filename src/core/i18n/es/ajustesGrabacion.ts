/** Diccionario español: ajustes: grabación, teclas y disco. Se fusiona en orden en `core/i18n.ts`. */
const ajustesGrabacion: Record<string, string> = {
  // ---- ajustes: grabación, teclas, disco (agente ajustes)
  "Resolution": "Resolución",
  "Native": "Nativa",
  "Native records at the game's window size (up to 1440p)":
    "Nativa graba al tamaño de la ventana del juego (hasta 1440p)",
  "Encoded on the GPU (NVENC), so your in-game FPS is untouched.":
    "Se codifica en la GPU (NVENC), así que tus FPS en partida no se tocan.",
  "It records locally with hardware encoding, at the resolution you picked, so your FPS is untouched.":
    "Graba en local con codificación por hardware, a la resolución que elijas, así que tus FPS no se tocan.",
  "Hotkeys": "Atajos de teclado",
  "Save replay": "Guardar repetición",
  "Saves the last 30 seconds as a clip while recording":
    "Guarda los últimos 30 segundos como clip mientras grabas",
  "Saving…": "Guardando…",
  "Reset": "Restablecer",
  "Reset to defaults": "Valores por defecto",
  "Video goes back to 60 FPS, High quality and Native resolution.":
    "El vídeo vuelve a 60 FPS, calidad alta y resolución nativa.",
  "Storage quota goes back to {n} GB and auto-prune is turned off. Your save location is not touched.":
    "La cuota vuelve a {n} GB y el borrado automático se apaga. Tu carpeta de guardado no se toca.",
  "{used} GB of {total} GB quota used": "{used} GB de la cuota de {total} GB",
  "Drive: {free} GB free of {total} GB": "Disco: {free} GB libres de {total} GB",
  "{n} GB free": "{n} GB libres",
  "Recording stops below 1 GB free": "Por debajo de 1 GB libre no se graba",
  "Notifications": "Avisos",
  "Recording could not start": "No se pudo empezar a grabar",
  "The game is still being tracked, but without video.":
    "La partida se sigue registrando, pero sin vídeo.",
  "Recording stopped on its own": "La grabación se paró sola",
  "The rest of the game has no video.": "El resto de la partida se queda sin vídeo.",
  "Interrupted game recovered": "Partida interrumpida recuperada",
  "The app closed while recording. What was captured is in your library.":
    "La app se cerró mientras grababa. Lo que se llegó a grabar está en tu biblioteca.",
  "There is a game being recorded. Install when it ends.":
    "Hay una partida grabándose. Instala cuando termine.",
  "Running low on disk space": "Queda poco espacio en disco",
  "Not enough free space to record this game":
    "No hay espacio libre para grabar esta partida",
  "Free up space or lower the storage quota.":
    "Libera espacio o baja la cuota de almacenamiento.",
  "Replay clip saved": "Clip de repetición guardado",
  "Reveal": "Ver en la carpeta",
  "Could not save the replay clip": "No se pudo guardar el clip de repetición",

  // ajustes: análisis automático
  "Analyze games on their own": "Analizar las partidas al terminar",
  "After each game, reads the map, your health and the waves from the video: a few minutes in the background. It stops if another game starts.":
    "Al acabar cada partida lee del vídeo el mapa, tu vida y las oleadas: unos minutos en segundo plano. Se para si empieza otra partida.",
};

export default ajustesGrabacion;
