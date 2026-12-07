/** Diccionario español: errores, clips y ajustes. Se fusiona en orden en `core/i18n.ts`. */
const erroresClips: Record<string, string> = {
  // ---------------------------------------------------------------- errores
  "No errors flagged yet": "Aún no has marcado ningún error",
  "Use the Error tool in the player to save a mistake and the lesson you took from it.":
    "Usa la herramienta Error del reproductor para guardar un fallo y la lección que sacaste.",
  "flagged": "marcados",
  "across": "en",
  "No note yet — open it to write what you learned.":
    "Sin nota — ábrelo para escribir qué aprendiste.",
  "more": "más",

  // ---------------------------------------------------------------- clips
  "No clips yet": "Aún no hay clips",
  "Use the clipping tool in the player to create clips of your best moments.":
    "Usa la herramienta de recorte del reproductor para crear clips de tus mejores momentos.",

  // ---------------------------------------------------------------- ajustes
  "Control Panel": "Panel de control",
  "Recorder status, audio capture and automatic match detection.":
    "Estado del grabador, captura de audio y detección automática de partidas.",
  "Storage": "Almacenamiento",
  "Riot Developer API": "API de desarrollador de Riot",
  "API Key (Development)": "Clave de API (desarrollo)",
  "Game Sound Capture": "Captura de sonido del juego",
  "Ready to record game sound": "Listo para grabar el sonido del juego",
  "Video Recording Quality": "Calidad de grabación",
  "Manual Test Recording": "Grabación de prueba manual",
  "Language": "Idioma",
  "Interface language. Saved with your settings.":
    "Idioma de la interfaz. Se guarda con tus ajustes.",
  "Minimap scale": "Escala del minimapa",
  "Read from League's settings at the start of each game, so minimap clicks are measured on your real minimap. Type a value from 0 to 3 only if the detected one is wrong; empty means automatic. Changing it recalculates past games in the background.":
    "Se lee de los ajustes de League al empezar cada partida, para medir los clics de minimapa sobre tu minimapa real. Escribe un valor de 0 a 3 solo si el detectado está mal; vacío es automático. Al cambiarlo se recalculan las partidas pasadas en segundo plano.",
  "League's settings not found": "No se encontraron los ajustes de League",
  "Detecting…": "Detectando…",
  "Detected: {scale}, {side}": "Detectado: {scale}, {side}",
  "right side": "a la derecha",
  "left side": "a la izquierda",
};

export default erroresClips;
