/** Diccionario español: patrones, mapa de muertes y predicción de rango. Se fusiona en orden en `core/i18n.ts`. */
const patrones: Record<string, string> = {
  // ---------------------------------------------------------------- patrones
  "When you die": "Cuándo mueres",
  "Where you die": "Dónde mueres",
  "Deaths get a map position when the game syncs with Riot.":
    "Las muertes ganan posición en el mapa cuando la partida se sincroniza con Riot.",
  "Your rank, game by game": "Tu puesto, partida a partida",
  "Ranks appear as games sync with Riot.": "Los puestos aparecen según las partidas se sincronizan con Riot.",
  "latest": "últimas",
  "What your presence buys": "Lo que compra tu presencia",
  "win prob. your team took elsewhere": "de prob. de victoria que tu equipo sacó lejos de ti",
  "stretches": "tramos",
  "Blind spot, game by game": "El punto ciego, partida a partida",
  "longest stretch without a look, per lane": "el rato más largo sin mirar, por carril",
  "This is the row to watch after training a lane: it is the only screen that can tell whether it is working.":
    "Esta es la fila que hay que mirar después de entrenar un carril: es la única pantalla que puede decir si está funcionando.",
  "Crossings": "Cruces",
  "Minute {a}–{b} is your worst window.": "El minuto {a}–{b} es tu peor tramo.",
  "{n} of your {total} deaths land there ({pct}%).":
    "Ahí caen {n} de tus {total} muertes ({pct}%).",
  "{n} notes across {total} deaths.": "{n} notas sobre {total} muertes.",
  "In your low map-checking games you die {pct}% more than in the high ones ({n} games).":
    "En tus partidas de mirar poco el mapa mueres un {pct}% más que en las de mirar mucho ({n} partidas).",
  "Your deaths barely change with how much you check the map ({n} games).":
    "Tus muertes apenas cambian con cuánto miras el mapa ({n} partidas).",
  "Gold @15 averages {vic} in your wins and {der} in your losses ({n} games).":
    "El oro @15 promedia {vic} en tus victorias y {der} en tus derrotas ({n} partidas).",
  "Comparisons, not causes: with this sample they point, they don't prove.":
    "Comparaciones, no causas: con esta muestra apuntan, no demuestran.",
  "by minute of game": "por minuto de partida",
  "What you flag yourself": "Lo que marcas tú",
  "notes": "notas",
  "deaths per win": "muertes por victoria",
  "deaths per loss": "muertes por derrota",
  "Early signal": "Indicio",
  "Likely pattern": "Patrón probable",
  "Solid pattern": "Patrón sólido",
  "Under 15 games this points at a tendency, not a conclusion. It sharpens as you record more.":
    "Con menos de 15 partidas esto marca una tendencia, no una conclusión. Se afina según grabas más.",
  "Enough games to steer by, though small gaps between windows are still noise.":
    "Ya hay partidas suficientes para orientarse, aunque las diferencias pequeñas entre tramos siguen siendo ruido.",
  "Enough games to trust the overall shape.":
    "Partidas suficientes para fiarse de la forma general.",
  "Not enough games yet": "Aún no hay partidas suficientes",
  "Once a few games are recorded, this screen starts showing what they have in common.":
    "Cuando haya unas cuantas grabadas, esta pantalla empieza a enseñar qué tienen en común.",
  "You haven't categorised any errors yet. The chart on the left comes from the recorded data; this one would come from your own reading of it.":
    "Todavía no has categorizado ningún error. El gráfico de la izquierda sale de los datos grabados; este saldría de tu lectura de ellos.",

  // mapa de muertes interactivo
  "Early (<14m)": "Early (<14m)",
  "Mid (14–25m)": "Mid (14–25m)",
  "Late (>25m)": "Late (>25m)",
  "Click a death to open that game at that exact moment.":
    "Haz clic en una muerte para abrir esa partida en ese momento exacto.",
  "Open this death in the player": "Abrir esta muerte en el reproductor",

  // estado de la predicción de rango
  "The rank forecast needs your Riot API key.":
    "La predicción de rango necesita tu clave de la API de Riot.",
  "Your Riot API key is invalid or has expired.":
    "Tu clave de la API de Riot no es válida o ha caducado.",
  "Go to Settings to set up the Riot API key": "Ir a Ajustes para configurar la Riot API Key",
  "Riot is rate limiting requests right now; the forecast retries on the next visit.":
    "Riot está limitando las peticiones ahora mismo; la predicción se reintenta en la próxima visita.",
  "At least 8 ranked games are needed to compute the projection ({n} so far).":
    "Se necesitan al menos 8 partidas ranked para calcular la proyección (por ahora {n}).",
};

export default patrones;
