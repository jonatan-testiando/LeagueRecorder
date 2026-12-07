/** Diccionario español: Hoy, onboarding, asistente y ventana de patrones. Se fusiona en orden en `core/i18n.ts`. */
const hoyOnboarding: Record<string, string> = {
  // ---- hoy y onboarding (agente hoy)
  // Tira de estado de "Hoy"
  "{key} saves the last 30 s": "{key} guarda los últimos 30 s",
  "Checking key…": "Comprobando la clave…",
  "Riot key OK": "Clave de Riot correcta",
  "No Riot key": "Sin clave de Riot",
  "Riot key expired": "Clave de Riot caducada",
  "Riot key rejected": "Riot rechaza tu clave",
  "Updating library": "Actualizando la biblioteca",

  // Primer arranque sin partidas
  "Play a game — it records itself": "Juega una partida: se graba sola",
  "Wardline watches for the League client. When a game starts it begins recording, and when it ends it syncs with Riot and files the game here. There is nothing to press.":
    "Wardline vigila el cliente de League. Cuando empieza una partida se pone a grabar, y al terminar la sincroniza con Riot y la archiva aquí. No hay nada que pulsar.",
  "Add your Riot key": "Añade tu clave de Riot",
  "Fix your Riot key": "Arregla tu clave de Riot",
  "Import a VOD": "Importar un VOD",
  "Your Riot key is working: the scoreboard, your rank and your impact score will be there from the first game.":
    "Tu clave de Riot funciona: el marcador, tu rango y tu nota de impacto estarán desde la primera partida.",
  "Without a Riot key the app still records and tracks your games; the scoreboard, rank and impact score need one.":
    "Sin clave de Riot la app sigue grabando y registrando tus partidas; el marcador, el rango y la nota de impacto sí la necesitan.",

  // Última partida
  "Last game": "Última partida",
  "See all": "Ver todas",
  "of 10 by impact": "de 10 por impacto",
  "top {n}% in your role": "top {n}% en tu puesto",
  "impact not computed yet": "impacto sin calcular todavía",
  "Tracked without video — the recording could not start, so only the data of this game was kept.":
    "Registrada sin vídeo: la grabación no pudo arrancar, así que de esta partida solo quedaron los datos.",
  "Open this game": "Abrir esta partida",
  "Review this game": "Revisar esta partida",
  "won": "ganado",
  "lost": "perdido",
  "even": "igualado",

  // Punto ciego
  "Couldn't read your camera looks": "No se pudieron leer tus miradas",
  "No camera data yet": "Aún no hay datos de cámara",
  "No lane stands out yet": "Todavía no destaca ningún carril",
  "The look reports are on disk but could not be read this time. It retries on the next visit.":
    "Los informes de miradas están en disco pero esta vez no se pudieron leer. Se reintenta al volver a entrar.",
  "This comes from the minimap looks detected in your recorded games. It appears once a game has been analysed.":
    "Sale de las miradas al minimapa detectadas en tus partidas grabadas. Aparece en cuanto se analice una.",
  "Across {games} games with look data, no lane is clearly the worst yet ({n} games and a 1:30 gap are needed).":
    "En {games} partidas con datos de miradas, ningún carril destaca todavía como el peor (hacen falta {n} partidas y un hueco de 1:30).",

  // Presión
  "In your last {games} games you absorbed {windows} stretches with more enemies on you than allies.":
    "En tus últimas {games} partidas aguantaste {windows} tramos con más rivales encima que aliados.",
  "Meanwhile your team took {towers} towers and {gold}k gold elsewhere — {wpa}% of win probability you did not get credit for.":
    "Mientras tanto tu equipo se llevó {towers} torres y {gold}k de oro lejos de allí: un {wpa}% de probabilidad de victoria que no se te apuntó.",
  "Nothing measured yet": "Todavía no hay nada medido",
  "Pressure is read from the enemy positions of your synced games. It appears once a few games have synced with Riot.":
    "La presión se lee de las posiciones rivales de tus partidas sincronizadas. Aparece cuando unas cuantas se hayan sincronizado con Riot.",

  // Tendencia
  "Trend": "Tendencia",
  "last {n} games vs the {p} before": "últimas {n} partidas frente a las {p} anteriores",
  "your last {n} games": "tus últimas {n} partidas",
  "win rate": "victorias",
  "pts": "pts",
  "avg impact percentile": "percentil de impacto medio",
  "needs impact on more games": "hace falta impacto en más partidas",
  "From your recorded games only. Two windows of ten: it points at a direction, it doesn't grade you.":
    "Solo con tus partidas grabadas. Dos ventanas de diez: señala una dirección, no te pone nota.",

  // Por revisar
  "moments reviewed": "momentos revisados",
  "Nothing pending: you went through every recorded game.":
    "Nada pendiente: has repasado todas las partidas grabadas.",

  // ---- asistente de primer arranque
  "Set up Wardline": "Configurar Wardline",
  "Step {n} of {total}": "Paso {n} de {total}",
  "Go to step {n}": "Ir al paso {n}",
  "Language & account": "Idioma y cuenta",
  "How it records": "Cómo graba",
  "After the game": "Después de la partida",
  "Three things the app cannot guess. Everything else it works out on its own.":
    "Tres cosas que la app no puede adivinar. Todo lo demás lo resuelve sola.",
  "Interface language": "Idioma de la interfaz",
  "optional": "opcional",
  "Check key": "Comprobar la clave",
  "Paste a key first, or skip this: the app records without it.":
    "Pega antes una clave, o sáltate esto: la app graba igual sin ella.",
  "Without a key the app still records and tracks your games. With one it also brings the scoreboard, your impact score, your rank and the pressure you absorbed.":
    "Sin clave la app sigue grabando y registrando tus partidas. Con ella trae además el marcador, tu nota de impacto, tu rango y la presión que aguantaste.",
  "League is detected automatically; nothing to press.":
    "League se detecta solo; no hay nada que pulsar.",
  "Save folder": "Carpeta de guardado",
  "That is the whole setup. This is what happens next.":
    "Eso es toda la configuración. Esto es lo que pasa a partir de ahora.",
  "You play.": "Juegas.",
  "The recorder starts and stops with the game. You never press anything.":
    "La grabadora arranca y para con la partida. No pulsas nada nunca.",
  "It syncs about a minute after the game ends.":
    "Se sincroniza como un minuto después de que acabe la partida.",
  "Scoreboard, rank, impact score and the pressure you absorbed land on their own.":
    "El marcador, el rango, la nota de impacto y la presión que aguantaste llegan solos.",
  "Today tells you what to work on.": "Hoy te dice en qué trabajar.",
  "One weakness at a time, with the games where it happened.":
    "Una debilidad cada vez, con las partidas en las que pasó.",
  "Library keeps every game": "La biblioteca guarda todas las partidas",
  "with its video and its review queue.": "con su vídeo y su cola de revisión.",
  "{key} saves the last 30 seconds": "{key} guarda los últimos 30 segundos",
  "while a game is being recorded, without stopping it.":
    "mientras se está grabando una partida, sin pararla.",
  "You can change all of this later in Settings.":
    "Todo esto se puede cambiar luego en Ajustes.",

  // ---- patrones: ventana temporal y umbrales
  "All time": "Todo",
  "Last 30 days": "Últimos 30 días",
  "Last 10 games": "Últimas 10 partidas",
  "This patch": "Este parche",
  "Patch {v}": "Parche {v}",
  "No games in this window. Widen the range or clear the role filter.":
    "No hay partidas en esta ventana. Amplía el rango o quita el filtro de puesto.",
  "Needs {n} more games": "Faltan {n} partidas",
  "Needs 1 more game": "Falta 1 partida",
  "comparisons that need a sample": "comparaciones que necesitan muestra",
  "Measured from the enemy positions of your synced games. It appears once a few games have synced with Riot.":
    "Se mide con las posiciones rivales de tus partidas sincronizadas. Aparece cuando unas cuantas se hayan sincronizado con Riot.",
  "all time": "histórico",
};

export default hoyOnboarding;
