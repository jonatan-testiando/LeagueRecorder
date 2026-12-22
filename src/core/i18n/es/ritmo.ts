/** Diccionario español: rediseño «Ritmo» y pantalla Coach. Se fusiona en orden en `core/i18n.ts`. */
const ritmo: Record<string, string> = {
  // Sección caída (components/ui/ErrorBoundary.tsx).
  "Section": "Sección",
  "This section failed to load": "Esta sección falló al cargar",
  "The rest of the app still works. Reload just this section, or copy the details to report it.":
    "El resto de la app sigue funcionando. Recarga solo esta sección o copia los detalles para avisar del fallo.",
  "Reload {section}": "Recargar {section}",
  "The app failed to load": "La app falló al cargar",
  "Reload the window to try again. If it happens again, copy the details to report it.":
    "Recarga la ventana para volver a intentarlo. Si vuelve a pasar, copia los detalles para avisar del fallo.",
  "Reload the window": "Recargar la ventana",
  "Copy details": "Copiar detalles",
  "Copied": "Copiado",
  // Carga de la biblioteca (Hoy y Biblioteca).
  "Loading your games…": "Cargando tus partidas…",
  // Bienvenida al abrir la app (BootSplash).
  "Welcome back": "Bienvenido de vuelta",
  "1 game ready": "1 partida lista",
  "{n} games ready": "{n} partidas listas",
  // Ajustes · Apariencia (rediseño «Ritmo», 3e).
  "Theme": "Tema",
  "Interface size": "Tamaño de la interfaz",
  "Scales text and everything else. Automatic grows it on screens wider than 1920 px.":
    "Escala la letra y todo lo demás. Automático la agranda en pantallas de más de 1920 px.",
  "System follows Windows. Neither theme uses pure black or pure white.":
    "Sistema sigue a Windows. Ningún tema usa negro ni blanco puros.",
  // Clips · reproductor de clips (rediseño «Ritmo», 3f).
  "Playback position": "Posición de reproducción",
  // Hoy (rediseño «Ritmo», 3a).
  "Sync": "Sincronizar",
  "no Riot data yet": "aún sin datos de Riot",
  "{n}%": "{n} %",
  "{n}% win chance": "{n} % de probabilidad de victoria",
  "What this moment moved your win chance": "Lo que este momento movió tu probabilidad de victoria",
  "A mistake that cost you": "Un error que te costó",
  "A play that paid off": "Jugada que valió",
  "Your focus · {n}-game plan": "Tu foco · plan de {n} partidas",
  "{k} of {n}": "{k} de {n}",
  "Watch your {n} worst plays": "Ver tus {n} peores jugadas",
  // Training y Análisis del vídeo (rediseño «Ritmo», 3g).
  "No load": "Sin carga",
  "Couldn't load the training settings: {msg}": "No se pudo cargar la configuración del entrenamiento: {msg}",
  "Grading…": "Corrigiendo…",
  "Analysed videos": "Vídeos analizados",
  // Biblioteca (rediseño «Ritmo», 3b).
  "No Riot": "Sin Riot",
  "No data": "Sin datos",
  "needs Riot": "falta Riot",
  "CS/min": "CS/min",
  "Play one: Wardline detects the client, records on its own and files the game here when it ends.":
    "Juega una: Wardline detecta el cliente, graba sola y la archiva aquí al terminar.",
  // Pantalla Coach (rediseño «Ritmo», fase 4).
  "Coach": "Coach",
  "How it's calculated": "Cómo se calcula",
  "Every play that lowers your team's win chance with you involved goes into a category. Its cost is the win chance lost, per game.":
    "Cada jugada en la que tu equipo pierde probabilidad de victoria y tú estás implicado entra en una categoría. Su coste es la victoria perdida, por partida.",
  "The line on each bar is its baseline: players of your role and rank in a corpus of games, or your own average for what only the video sees (map looks, fog).":
    "La raya de cada barra es su baremo: jugadores de tu rol y rango en un corpus de partidas, o tu propia media en lo que sólo ve el vídeo (miradas al mapa, niebla).",
  "A plan lasts {n} games. At the end they're compared with what was expected without changing anything (a focus picked for being your worst comes down on its own), and it only says you improved if the 90% interval rules out chance.":
    "Un plan dura {n} partidas. Al acabar se comparan con lo que se esperaba sin cambiar nada (un foco elegido por ser lo peor baja solo), y sólo dice que mejoraste si el intervalo al 90 % descarta la casualidad.",
  "no baseline yet": "aún sin baremo",
  "baseline: your own average (Riot's data can't see it)": "baremo: tu propia media (Riot no lo ve)",
  "baseline: your role in {band}": "baremo: tu rol en {band}",
  "baseline: your role in the rank of each game": "baremo: tu rol en el rango de cada partida",
  "Abandon the plan?": "¿Abandonar el plan?",
  "The {k} games you've played stay in your history as an abandoned plan. You can start another whenever you like.":
    "Las {k} partidas que llevas se quedan en el historial como un plan abandonado. Puedes empezar otro cuando quieras.",
  "Abandon": "Abandonar",
  "Abandon the plan": "Abandonar el plan",
  "Couldn't load the Coach": "No se pudo cargar el Coach",
  "Your games are fine: the Coach couldn't read its data this time.":
    "Tus partidas están bien: el Coach no pudo leer sus datos esta vez.",
  "Couldn't work this out this time. It retries on the next game.":
    "No se pudo calcular esta vez. Se reintenta con la próxima partida.",
  "Couldn't read your plans. It retries on the next game.":
    "No se pudieron leer tus planes. Se reintenta con la próxima partida.",
  "None of these plays kept its video.": "Ninguna de estas jugadas conserva su vídeo.",
  "Watch your worst plays": "Ver tus peores jugadas",
  "Watch your worst play": "Ver tu peor jugada",
  "Watch your worst play with video": "Ver tu peor jugada con vídeo",
  "Watch your {n} worst plays with video": "Ver tus {n} peores jugadas con vídeo",
  "Exercise: camera control": "Ejercicio: control de cámara",
  "Exercise: map reading": "Ejercicio: lectura de mapa",
  "Before the plan they cost you {before}% win chance per game.":
    "Antes del plan te costaban un {before}% de victoria por partida.",
  "Before the plan they cost you {before}% win chance per game; at your usual rate, {base}%.":
    "Antes del plan te costaban un {before}% de victoria por partida; con tu tasa de siempre, un {base}%.",
  "Before the plan they cost you {before}% win chance per game; in your rank, {base}%.":
    "Antes del plan te costaban un {before}% de victoria por partida; en tu rango, un {base}%.",
  "Without changing anything, {p}% is expected: a focus picked for being your worst comes down on its own.":
    "Sin cambiar nada se espera un {p}%: un foco elegido por ser lo peor baja solo.",
  "Last game: clean": "Última partida: limpia",
  "Last game: 1 play, −{p}%": "Última partida: 1 jugada, −{p}%",
  "Last game: {n} plays, −{p}%": "Última partida: {n} jugadas, −{p}%",
  "plan average −{p}%": "media del plan −{p}%",
  "expected −{p}%": "se esperaba −{p}%",
  "1 didn't measure the focus": "1 no midió el foco",
  "{n} didn't measure the focus": "{n} no midieron el foco",
  "A game that ended before the stretch, or without the video the category needs, doesn't measure the focus.":
    "Una partida que acabó antes del tramo, o sin el vídeo que pide la categoría, no mide el foco.",
  "{n}-game plan · since {date}": "Plan de {n} partidas · desde el {date}",
  "In progress": "En curso",
  "Plays of your focus in each game of the plan": "Jugadas de tu foco en cada partida del plan",
  "Game {i}: still to play": "Partida {i}: por jugar",
  "{k} of {n} games": "{k} de {n} partidas",
  "No games yet. Each game synced with Riot comes in by itself.":
    "Aún ninguna partida. Cada partida sincronizada con Riot entra sola.",
  "No reminders during the game: the plan lives here and in Today.":
    "Sin avisos durante la partida: el plan se mira aquí y en Hoy.",
  "Your focus · you abandoned the last plan on {date}": "Tu foco · abandonaste el último plan el {date}",
  "A plan: play {n} games with this in mind. At the end, your last {k} games before it ({p}% per game) are compared with the {n} of the plan, with their margin of error.":
    "Un plan: juega {n} partidas con esto en mente. Al acabar, tus últimas {k} de antes ({p}% por partida) se comparan con las {n} del plan, con su margen de error.",
  "A plan: play {n} games with this in mind. At the end they're compared with your games before it, with their margin of error.":
    "Un plan: juega {n} partidas con esto en mente. Al acabar se comparan con tus partidas de antes, con su margen de error.",
  "Try this plan again": "Repetir este plan",
  "Start the plan": "Empezar el plan",
  "Improved": "Mejoró",
  "Same": "Igual",
  "Got worse": "Empeoró",
  "Short sample": "Muestra corta",
  "Abandoned": "Abandonado",
  "Improved: even at the edge of the interval, your ten games cost you less than expected without changing anything.":
    "Mejoró: aun en el extremo del intervalo, tus diez partidas te costaron menos de lo esperado sin cambiar nada.",
  "Worse: even at the edge of the interval, your ten games cost you more than expected.":
    "Empeoró: aun en el extremo del intervalo, tus diez partidas te costaron más de lo esperado.",
  "Same: if there was a change it was small; the interval fits within ±{p} points per game.":
    "Igual: si hubo cambio, fue pequeño; el intervalo cabe en ±{p} puntos por partida.",
  "With ten games it can't be told apart: the change is between {a} and {b} points per game. It doesn't say you didn't improve; it says ten games aren't enough to know.":
    "Con diez partidas no se distingue: el cambio está entre {a} y {b} puntos por partida. No dice que no mejoraras; dice que diez partidas no bastan para saberlo.",
  "With so few games that measure the focus, it can't be told apart. It doesn't say you didn't improve; it says there isn't enough to know.":
    "Con tan pocas partidas que midan el foco no se distingue. No dice que no mejoraras; dice que no hay bastante para saberlo.",
  "Plan finished · {k} of {n} games · {from} – {to}": "Plan terminado · {k} de {n} partidas · {from} – {to}",
  "Before": "Antes",
  "per game · {n} earlier": "por partida · {n} previas",
  "Expected without changing anything": "Sin cambiar nada se esperaba",
  "it comes down on its own": "baja solo",
  "Your ten": "Tus diez",
  "per game · {n} of the plan": "por partida · {n} del plan",
  "Change against what was expected ({p}% interval)": "Cambio frente a lo esperado (intervalo al {p} %)",
  "{a} to {b} per game": "de {a} a {b} por partida",
  "touches zero": "toca el cero",
  "doesn't touch zero": "no toca el cero",
  "Same focus, another try": "El mismo foco, otro intento",
  "Next proposed focus": "Siguiente foco propuesto",
  "−{p}% per game in your last {n} games": "−{p}% por partida en tus últimas {n}",
  "Where the game slips away": "Dónde se te va la partida",
  "win chance lost per game · line = baseline": "victoria perdida por partida · raya = baremo",
  "No category has cost you anything yet.": "Ninguna categoría te ha costado nada todavía.",
  "Your grade by stretch": "Tu nota por tramo",
  "percentile in your rank": "percentil en tu rango",
  "percentile in your rank · line = median": "percentil en tu rango · raya = mediana",
  "{n} games · your focus is in this stretch": "{n} partidas · tu foco está en este tramo",
  "Underlined: the stretch of your focus.": "Subrayado: el tramo de tu foco.",
  "≈ baseline": "≈ baremo",
  "{p} worse": "{p} peor",
  "{p} better": "{p} mejor",
  "Against the baseline, in points of win chance per game": "Frente al baremo, en puntos de victoria por partida",
  "Earlier plans": "Planes anteriores",
  "None yet. When you finish one, its before and after stay here.":
    "Aún ninguno. Cuando termines uno, su antes y después se quedan aquí.",
  "abandoned after {k} of {n} games": "abandonado con {k} de {n} partidas",
  "from {a}% to {b}% per game": "de {a}% a {b}% por partida",
  "and {n} more": "y {n} más",
  "The Coach needs {n} analysed games": "El Coach necesita {n} partidas analizadas",
  "You have {k}. With fewer, any focus would be noise. Meanwhile, Patterns shows what can already be seen, marked as a lead.":
    "Llevas {k}. Con menos, cualquier foco sería ruido. Mientras tanto, Patrones te enseña lo que ya se ve, con la etiqueta «indicio».",
  "Go to Patterns": "Ir a Patrones",
  "{k} of {n} · up to 14 games the focus comes marked as a lead":
    "{k} de {n} · hasta las 14 partidas, el foco sale marcado como «indicio»",
  "focus plays": "jugadas del foco",
  "Next focus": "Siguiente foco",
  "{champion} · {date} · plays: {n} · −{p}% win chance":
    "{champion} · {date} · jugadas: {n} · −{p}% de victoria",
  // Hoy · enlace al Coach (rediseño «Ritmo»).
  "See the plan": "Ver el plan",
  // Reproductor (3c) y Patrones (3d) del rediseño «Ritmo».
  "speed": "velocidad",
  "Team {v} gold": "Equipo {v} de oro",
  "{v} vs {champion}": "{v} frente a {champion}",
  "{v} vs your lane opponent": "{v} frente a tu rival",
  "{n} moments": "{n} momentos",
  "+{n} more": "+{n} más",
  "Your focus · from the Coach": "Tu foco · del Coach",
  "Plan {k} of {n}": "Plan {k} de {n}",
  "Before the plan": "Antes del plan",
  "Expected": "Se esperaba",
  "if nothing changed": "sin cambiar nada",
  "In the plan": "En el plan",
  "Your {n} games": "Tus {n} partidas",
  "Win chance it costs you per game": "Probabilidad de victoria que te cuesta por partida",
  "No change": "Igual",
  "With {n} games it can't be told apart yet.": "Con {n} partidas aún no se distingue.",
  "With {n} games it can't be told apart: the change is between {a} and {b} points per game.":
    "Con {n} partidas no se distingue: el cambio está entre {a} y {b} puntos por partida.",
  "Below what was expected without changing anything: between {a} and {b} points per game.":
    "Por debajo de lo esperado sin cambiar nada: entre {a} y {b} puntos por partida.",
  "Above what was expected without changing anything: between {a} and {b} points per game.":
    "Por encima de lo esperado sin cambiar nada: entre {a} y {b} puntos por partida.",
  "The same as expected without changing anything: between {a} and {b} points per game.":
    "Igual que lo esperado sin cambiar nada: entre {a} y {b} puntos por partida.",
  "Your usual rate": "Tu media",
  "Your rank": "Tu rango",
  "It costs you": "Te cuesta",
  "At your usual rate": "Con tu tasa de siempre",
  "In your rank": "En tu rango",
  "A {n}-game plan in the Coach measures the before and after.":
    "Un plan de {n} partidas en el Coach mide el antes y el después.",
  "Open the Coach": "Abrir el Coach",
  "click a dot = that moment": "clic en un punto = ese instante",
  "{window} (your focus)": "{window} (tu foco)",
  // Reproductor · inspector Partida e Impacto (rediseño «Ritmo», 3c y 4.4).
  "What this game cost you": "Lo que te costó esta partida",
  "What all your deaths cost your team in win probability, with their share of what the enemy took right after.":
    "Lo que costaron todas tus muertes a tu equipo en probabilidad de victoria, con su parte de lo que el rival tomó justo después.",
  "Death to the enemy jungler": "Muerte al jungla rival",
  "Caught from the fog": "Te abren desde la niebla",
  "Thrown while ahead": "Tirada con ventaja",
  "Caught away from your lane": "Muerte lejos de tu carril",
  "Death at a tower": "Muerte junto a una torre",
  "Died without trading back": "Muerte sin devolver daño",
  "Death before an enemy objective": "Muerte antes de un objetivo rival",
  "Death without looking at the map": "Muerte sin mirar el mapa",
  "thrown (team ≥ 65%)": "tirada (equipo ≥ 65 %)",
  "before an enemy objective": "antes de objetivo rival",
  "the dragon": "el dragón",
  "the Baron": "el Barón Nashor",
  "the Rift Herald": "el Heraldo de la Grieta",
  "the Void Grubs": "las larvas del Vacío",
  "And {objective} {s} s later: {p}% more.": "Y {objective} {s} s después: {p} % más.",
  "And {objective} right after: {p}% more.": "Y {objective} justo después: {p} % más.",
  "Your team had a {p}% win chance.": "Tu equipo tenía un {p} % de victoria.",
  "Watch it in the video": "Verla en el vídeo",
  "Watch the {n} in a row": "Ver las {n} seguidas",
  "One more death: {cost}": "Una muerte más: {cost}",
  "{n} more deaths: {cost}": "{n} muertes más: {cost}",
  // «Lo que te costó esta partida»: los objetivos rivales sin ti (coach).
  "What your deaths and the enemy objectives taken without you cost your team in win probability.":
    "Lo que costaron a tu equipo, en probabilidad de victoria, tus muertes y los objetivos rivales hechos sin ti.",
  "{objective} without you": "{objective} sin ti",
  "{n} {objective} without you": "{n} {objective} sin ti",
  "The enemy gained {p}% and you were the only one of your team missing.":
    "El rival ganó un {p} % y de tu equipo solo faltabas tú.",
  "The enemy gained {p}%, split among the {n} of your team who were missing.":
    "El rival ganó un {p} %, repartido entre los {n} de tu equipo que faltaban.",
  "The enemy gained {p}%.": "El rival ganó un {p} %.",
  "Buying, or next to your fountain.": "Comprando, o junto a tu fuente.",
  "Still dead from a death more than a minute before.": "Aún muerto, de una muerte de más de un minuto antes.",
  "More than 2,000 units from the pit, by your icon on the minimap of the video.":
    "A más de 2.000 unidades del foso, según tu icono en el minimapa del vídeo.",
  "More than 3,000 units from the pit, by Riot's position once a minute: right about 4 times in 5.":
    "A más de 3.000 unidades del foso, según la posición de Riot una vez por minuto: acierta unas 4 de cada 5 veces.",
  "One more objective without you: {cost}": "Un objetivo más sin ti: {cost}",
  "{n} more objectives without you: {cost}": "{n} objetivos más sin ti: {cost}",
  "under 0.1% win chance": "menos de un 0,1 % de victoria",
  "What this game cost you, your rival and the pressure you took come from Riot's data for the game.":
    "Lo que te costó la partida, tu rival y la presión que absorbiste salen de los datos de Riot de la partida.",
  "Impact needs your Riot API key": "Impacto necesita tu clave de la API de Riot",
  "Couldn't load Riot's data for this game": "No se pudieron cargar los datos de Riot de esta partida",
  "Usually it's the connection or a hiccup in Riot's API: trying again is enough.":
    "Suele ser la conexión o un tropiezo de la API de Riot: basta con reintentar.",
  "Game sections": "Secciones de la partida",
  // Raíl de siete secciones y sus pantallas hermanas (2026-12-21).
  "Saved items": "Guardados",
  "Practice": "Práctica",
  "Imported videos": "Vídeos importados",
  "Back to {place}": "Volver a {place}",
  "More actions": "Más acciones",
  "Analyze a video from outside the app, or go back to the ones you imported":
    "Analiza un vídeo de fuera de la app o vuelve a los que ya importaste",
};

export default ritmo;
