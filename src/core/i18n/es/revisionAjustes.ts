/** Diccionario español: revisión y ajustes. Se fusiona en orden en `core/i18n.ts`. */
const revisionAjustes: Record<string, string> = {
  // ---------------------------------------------------------------- revisión
  "Review": "Revisión",
  "Events": "Eventos",
  "Notes": "Notas",
  "Impact": "Impacto",
  // "Stats" y "Analytics" eran dos pestañas para lo mismo: ahora son "Match".
  "Match": "Partida",

  // ---------------------------------------------------------------- ajustes
  "What the recorder does, where it saves, and how it talks to Riot.":
    "Qué graba, dónde lo guarda y cómo habla con Riot.",
  "Recorder": "Grabador",
  "Video": "Vídeo",
  "Idle": "En espera",
  "League client": "Cliente de League",
  "Read-only. Gives the queue and the exact game ID, so the Riot sync doesn't have to guess by duration.": "Solo lectura. Da la cola y el id exacto de la partida, para que la sincronización con Riot no tenga que adivinarla por la duración.",
  "Not detected": "No detectado",
  "In the client": "En el cliente",
  "In a lobby": "En una sala",
  "In queue": "En cola",
  "Checked into Clash": "Inscrito en Clash",
  "Match found": "Partida encontrada",
  "Champion select": "Selección de campeón",
  "Loading the game": "Cargando la partida",
  "In game": "En partida",
  "Reconnecting": "Reconectando",
  "Waiting for stats": "Esperando estadísticas",
  "Post-game": "Post-partida",
  "Game ended with an error": "La partida acabó con un error",
  "Game sound": "Sonido del juego",
  "No capture device": "Sin dispositivo de captura",
  "Re-detect": "Volver a detectar",
  "Disk": "Disco",
  "How to enable game sound capture": "Cómo activar la captura del sonido del juego",
  "Install Screen Capturer Recorder (already in your Downloads folder): run the setup as administrator. It adds the virtual-audio-capturer device, which captures exactly what you hear. Then hit Re-detect. Meanwhile it records with the microphone if there is one.":
    "Instala Screen Capturer Recorder (ya está en tu carpeta de Descargas): ejecuta el instalador como administrador. Añade el dispositivo virtual-audio-capturer, que captura exactamente lo que oyes. Luego pulsa «Volver a detectar». Mientras tanto graba con el micrófono, si hay.",
  "Quality": "Calidad",
  "Constant quality: a lower CQ is sharper and heavier.":
    "Calidad constante: un CQ más bajo es más nítido y más pesado.",
  "High": "Alta",
  "Medium": "Media",
  "Low": "Baja",
  "Frame rate": "Fotogramas",
  "Captured at 1080p on the GPU (NVENC); higher resolutions are scaled down.":
    "Se captura a 1080p en la GPU (NVENC); las resoluciones mayores se reescalan.",
  "Change": "Cambiar",
  "Save location": "Carpeta de guardado",
  "Directory where videos and clips are saved": "Carpeta donde se guardan los vídeos y los clips",
  "Max Storage Quota (GB)": "Cuota máxima de disco (GB)",
  "The oldest videos are deleted first when recordings go over this. Stats and notes stay. Minimum {n} GB.":
    "Se borran primero los vídeos más antiguos cuando las grabaciones pasan de aquí. Las cifras y las notas se quedan. Mínimo {n} GB.",
  "Auto-prune Age (Days)": "Borrado automático (días)",
  "Deletes videos older than this; stats, notes and clips stay. 0 disables it. Imported VODs and matches with favourited clips are never touched.":
    "Borra los vídeos más viejos que esto; las cifras, las notas y los clips se quedan. 0 lo desactiva. Los VODs importados y las partidas con clips favoritos no se tocan nunca.",
  "Interface and account": "Interfaz y cuenta",
  "Riot API key": "Clave de la API de Riot",
  "Needed for the scoreboard and your stats. Saved when you leave the field. A development key expires every 24 hours; a personal one does not.":
    "Hace falta para el marcador y tus cifras. Se guarda al salir del campo. La clave de desarrollo caduca cada 24 horas; la personal no.",
  "Key saved and working": "Clave guardada y funcionando",
  "The key is not valid": "La clave no es válida",
  "Pressure you absorbed": "Presión que absorbiste",
  "Confirmed frame by frame in the video": "Confirmado cuadro a cuadro en el vídeo",
  "Lower bound: the API only gives one position per minute": "Cota inferior: la API solo da una posición por minuto",
  "No stretches detected in this game.": "No se detectó ningún tramo en esta partida.",
  "Stretches where more enemies were on you than allies. What your team took elsewhere is what your presence bought.":
    "Tramos con más rivales encima de ti que aliados. Lo que tu equipo se llevó en otra zona es lo que compró tu presencia.",
  "enemies on you": "rivales encima",
  "you die": "mueres",
  "tower": "torre",
  "towers": "torres",
  "inhibitor": "inhibidor",
  "inhibitors": "inhibidores",
  "plate": "placa",
  "plates": "placas",
  "epic": "épico",
  "epics": "épicos",
  "objectives": "objetivos",
  "win %": "% victoria",
  "vs role": "vs rol",
  "of 10": "de 10",
  "rank · score": "puesto · nota",
  "Open the game to compute it": "Abre la partida para calcularlo",
  "total": "total",
  "This will delete videos": "Esto borrará vídeos",
  "With these limits 1 video ({size} GB) is deleted within the hour, and it can't be recovered. Stats, notes and clips stay.":
    "Con estos límites se borrará 1 vídeo ({size} GB) en menos de una hora, y no se puede recuperar. Las estadísticas, las notas y los clips se quedan.",
  "With these limits {n} videos ({size} GB) are deleted within the hour, the oldest first, and they can't be recovered. Stats, notes and clips stay.":
    "Con estos límites se borrarán {n} vídeos ({size} GB) en menos de una hora, empezando por los más antiguos, y no se pueden recuperar. Las estadísticas, las notas y los clips se quedan.",
  "Save and delete": "Guardar y borrar",
  "kills": "asesinatos",
  "structures": "estructuras",
  "Your impact": "Tu impacto",
  "Win probability you added, and where it came from. The four parts add up to your total.":
    "La probabilidad de victoria que aportaste, y de dónde salió. Las cuatro partes suman tu total.",
};

export default revisionAjustes;
