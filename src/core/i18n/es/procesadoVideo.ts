/** Diccionario español: procesado del vídeo. Se fusiona en orden en `core/i18n.ts`. */
const procesadoVideo: Record<string, string> = {
  // ------------------------------------------------- procesado del vídeo
  "Where you looked": "Dónde miraste",
  "Top": "Top",
  "Mid": "Mid",
  "Bot": "Bot",
  "Your minimap clicks, by lane. The gap is the longest stretch you left that lane unwatched.":
    "Tus clics de minimapa, por carril. El hueco es el rato más largo que dejaste ese carril sin mirar.",
  "Longest blind spot": "El punto ciego más largo",
  "looks": "miradas",
  "Video analysis": "Análisis del vídeo",
  "Positions read from the video: the stretches below are measured, not estimated.":
    "Posiciones leídas del vídeo: los tramos de abajo están medidos, no estimados.",
  "Not available for this game: it needs the video, the detector and the Riot data.":
    "No disponible en esta partida: hacen falta el vídeo, el detector y los datos de Riot.",
  "Without it each stretch is a lower bound: the API only gives one position per minute. Takes about three minutes and can be stopped; what it has done is kept.":
    "Sin él cada tramo es una cota inferior: la API solo da una posición por minuto. Tarda unos tres minutos y se puede parar; lo que lleve hecho no se pierde.",
  "Analyze the video": "Analizar el vídeo",
  "Resume analysis": "Reanudar el análisis",
  "reading the minimap, about three minutes": "leyendo el minimapa, unos tres minutos",
  "The video analysis failed. Check the log for details.":
    "El análisis del vídeo falló. El motivo está en el registro.",
  "Stop": "Parar",

  "Your team": "Tu equipo",
  "Enemy team": "Equipo rival",
  "Real credit": "Crédito real",
  "Kill gold as the scoreboard hands it out (last hit) versus how it splits by damage actually dealt.":
    "El oro de los asesinatos como lo reparte el marcador (al que remata) frente a cómo se reparte por el daño que puso cada uno.",
  "scoreboard": "marcador",
  "real": "real",
  "gap": "desfase",
  "Most expensive death": "Muerte más cara",
  "minute": "minuto",
  "Advanced": "Avanzado",
  "AI dataset generator": "Generador de dataset para la IA",
  "Extracts frames at the moment of each click to train the detector. Off unless you are working on the model.":
    "Extrae fotogramas en el momento de cada clic para entrenar el detector. Apagado salvo que estés trabajando en el modelo.",
  "Updates": "Actualizaciones",
  "Version {v} installed.": "Versión {v} instalada.",
  "Check for Updates": "Buscar actualizaciones",
  "Checking…": "Comprobando…",
  "Checking for updates…": "Buscando actualizaciones…",
  "MVP": "MVP",
  "Starting download…": "Empezando la descarga…",
  "Downloading…": "Descargando…",
  "Install v{v}": "Instalar v{v}",
  "Installing v{v}…": "Instalando v{v}…",
  "The app restarts by itself in a few seconds.": "La app se reinicia sola en unos segundos.",
  "Downloading in the background. You can keep using the app.":
    "Descargando en segundo plano. Puedes seguir usando la app.",
  "Downloaded and ready. One click: it installs and the app comes back by itself.":
    "Descargada y lista. Un clic: se instala y la app vuelve sola.",
  "Update ready": "Actualización lista",
  "Downloaded and ready. Installing takes a few seconds.":
    "Descargada y lista. Instalarla son unos segundos.",
  "Restart and install": "Reiniciar e instalar",
  "Version {v} downloaded and ready. Installing takes a few seconds and the app reopens by itself.":
    "Versión {v} descargada y lista. Instalarla son unos segundos y la app se vuelve a abrir sola.",
  "Installing update…": "Instalando la actualización…",
  "The app will close and reopen by itself when it finishes. Do not close it.":
    "La app se cerrará y volverá a abrirse sola al terminar. No la cierres tú.",
  "Your app is already on the latest version.": "Ya tienes la última versión.",
  "Your app is already up to date.": "Ya estás al día.",
  "Failed to check for updates.": "No se han podido buscar actualizaciones.",
  "Tools": "Herramientas",
  "Manual test recording": "Grabación manual de prueba",
  "Checks that FFmpeg and GPU encoding work before trusting a real match.":
    "Comprueba que FFmpeg y la codificación por GPU funcionan antes de fiarte en una partida de verdad.",
  "Stop and save": "Parar y guardar",
  "Record screen": "Grabar pantalla",
  "name": "nombre",
  "How automatic recording works": "Cómo funciona la grabación automática",
  "The background service connects to the in-game API on port 2999 when a match starts.":
    "El servicio en segundo plano se conecta a la API del juego en el puerto 2999 al empezar una partida.",
  "It records locally at 1080p with hardware encoding, so your FPS is untouched.":
    "Graba en local a 1080p con codificación por hardware, así que no te toca los FPS.",
  "It logs kills, deaths, assists and objectives with their timestamps.":
    "Apunta kills, muertes, asistencias y objetivos con su marca de tiempo.",
  "It saves everything when the match ends, with no action from you.":
    "Lo guarda todo al terminar la partida, sin que hagas nada.",
  "It needs ffmpeg on your Windows PATH; without it the recorder cannot start.":
    "Necesita ffmpeg en el PATH de Windows; sin él el grabador no puede arrancar.",
  "Detected audio devices": "Dispositivos de audio detectados",
  "used for the game": "usado para el juego",
};

export default procesadoVideo;
