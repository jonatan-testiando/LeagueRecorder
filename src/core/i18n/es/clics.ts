/** Diccionario español: tus clics. Se fusiona en orden en `core/i18n.ts`. */
const clics: Record<string, string> = {
  // ---- Tus clics (ClicksSection, clics.rs)
  "Your clicks":
    "Tus clics",
  "actions per minute":
    "acciones por minuto",
  "Keys and clicks per minute, the same APM as in the rest of the app.":
    "Teclas y clics por minuto: el mismo APM que en el resto de la app.",
  "Mouse travel":
    "Recorrido",
  "{n} m/min":
    "{n} m/min",
  "{n} m in total":
    "{n} m en total",
  "How far your cursor moved per minute alive, in metres of a 1080p screen at 96 dpi: the same unit for every game, whatever your monitor.":
    "Cuánto se movió tu cursor por minuto vivo, en metros de una pantalla de 1080p a 96 ppp: la misma unidad en todas las partidas, sea cual sea tu monitor.",
  "Efficiency":
    "Eficiencia",
  "straight line between clicks":
    "de línea recta entre clics",
  "The straight line from one click to the next, divided by the path your cursor actually took. 100% is always in a straight line; detours and wiggles bring it down. Pairs of clicks more than 5 s apart, or with a trip to the screen edge in between (a camera pan), don't count.":
    "La línea recta de un clic al siguiente dividida por el camino que hizo de verdad tu cursor. 100% es ir siempre en línea recta; los rodeos y los titubeos lo bajan. No cuentan los pares de clics separados por más de 5 s ni los que tienen un viaje al borde de la pantalla en medio (un paneo de cámara).",
  "straight between clicks, {px} px apart":
    "recto entre clics, a {px} px uno de otro",
  "Edge pans":
    "Paneos por el borde",
  "{n}/min":
    "{n}/min",
  "{n} in the game":
    "{n} en la partida",
  "Times your cursor went to the edge of the screen. With the camera unlocked that pans it; with it locked, it's a trip for nothing. They don't count against your efficiency.":
    "Veces que tu cursor llegó al borde de la pantalla. Con la cámara suelta eso la desplaza; con ella bloqueada, es un viaje para nada. No cuentan contra tu eficiencia.",
  "{n} clicks":
    "{n} clics",
  "Left and right clicks per second alive.":
    "Clics izquierdos y derechos por segundo vivo.",
  "Mouse still":
    "Ratón quieto",
  "{time} of your time alive":
    "{time} de tu tiempo vivo",
  "Stretches of 1 s or more in which the cursor stayed within 5 px of where it stopped, alive only. Recalls and waiting for a wave count too.":
    "Rachas de 1 s o más en las que el cursor no se apartó más de 5 px de donde se paró, solo vivo. Las vueltas a base y esperar una oleada también cuentan.",
  "{arrow} {n} points":
    "{arrow} {n} puntos",
  "{arrow} 1 point":
    "{arrow} 1 punto",
  "The arrows compare with your previous game.":
    "Las flechas te comparan con tu partida anterior.",
  "Clicks per second":
    "Clics por segundo",
  "How your hand moved in this game, only while your champion was alive.":
    "Cómo se movió tu mano en esta partida, solo mientras tu campeón estaba vivo.",
  "The arrows compare with your median of the previous {n} games.":
    "Las flechas te comparan con tu mediana de las {n} partidas anteriores.",
  "There are no earlier games with a mouse trail to compare with yet.":
    "Aún no hay partidas anteriores con estela del ratón con las que comparar.",
  "Without Riot's timeline your deaths aren't known, so they count as time alive.":
    "Sin la timeline de Riot no se saben tus muertes, así que cuentan como tiempo vivo.",
  "Your median: {v}":
    "Tu mediana: {v}",
  "as usual":
    "como siempre",
  "What to draw":
    "Qué dibujar",
  "Cursor":
    "Cursor",
  "Clicks":
    "Clics",
  "Drag a box to count your visits":
    "Arrastra una caja para contar tus visitas",
  "{secs} s inside · {n} visits":
    "{secs} s dentro · {n} visitas",
  "Watch this visit":
    "Ver esta visita",
  "Your cursor never stayed a second in that box.":
    "Tu cursor nunca estuvo un segundo seguido en esa caja.",
  "Stretch at {time}: {pct} straight, {path} px of path for {straight} px of straight line.":
    "Tramo del {time}: {pct} recto, {path} px de camino para {straight} px de línea recta.",
  "Where your cursor spent its time. The dashed box is the minimap; the cross, your champion with the camera locked.":
    "Dónde pasó el tiempo tu cursor. El recuadro discontinuo es el minimapa; la cruz, tu campeón con la cámara bloqueada.",
  "Where you clicked, left and right together.":
    "Dónde clicaste, izquierdo y derecho juntos.",
  "Your 10-click stretches":
    "Tus tramos de 10 clics",
  "Ten clicks in a row without a pause or a death in between, ranked by efficiency. Stretches where the hand barely moved (ten clicks on the same target) don't enter.":
    "Diez clics seguidos sin una pausa ni una muerte en medio, ordenados por eficiencia. No entran los tramos en los que la mano apenas se movió (diez clics al mismo objetivo).",
  "Which stretches":
    "Qué tramos",
  "Straightest":
    "Más rectos",
  "Most crooked":
    "Más torcidos",
  "Not enough clicks in a row to rank.":
    "No hay clics seguidos suficientes para ordenarlos.",
  "Your click rhythm":
    "Tu ritmo de clic",
  "How often you click when you click in a row (gaps under 1.5 s). Regularity is 100 when every gap is the same and drops the more they vary. Listen plays it back as a metronome.":
    "Cada cuánto clicas cuando clicas seguido (huecos de menos de 1,5 s). La regularidad es 100 si todos los huecos son iguales y baja cuanto más varían. «Escuchar» lo hace sonar como un metrónomo.",
  "Not enough clicks in a row to measure a rhythm.":
    "No hay clics seguidos suficientes para medir un ritmo.",
  "Attack · left click":
    "Ataque · clic izquierdo",
  "Movement · right click":
    "Movimiento · clic derecho",
  "{hz} per second · every {ms} ms · regularity {c}/100":
    "{hz} por segundo · cada {ms} ms · regularidad {c}/100",
  "Listen":
    "Escuchar",
  "Map of your cursor on the screen":
    "Mapa de tu cursor en la pantalla",
  // ---- pantalla Tus clics (ClicksPanel)
  "Your hand game after game":
    "Tu mano partida a partida",
  "Direction of your movement orders in fights":
    "Rumbo de tus órdenes de movimiento en las peleas",
  "{n} of {total} {unit}":
    "{n} de {total} {unit}",
  "at random: {p}":
    "al azar: {p}",
  "Your orders land on the diagonals about as often as random clicks would: you aren't looking for the 45° angle yet. That's exactly what DOPA trains.":
    "Tus órdenes caen en las diagonales más o menos como caerían clics al azar: todavía no buscas el ángulo de 45°. Justo lo que entrena DOPA.",
  "When you change direction you look for the diagonal more than when you just walk: the habit is there, now it has to be in every dodge.":
    "Al cambiar de rumbo buscas la diagonal más que cuando solo andas: el hábito está, ahora tiene que estar en cada esquiva.",
  "You land on the diagonals more often than random clicks would. Keep it up in the turns, which are the dodges.":
    "Caes en las diagonales más que unos clics al azar. Mantenlo en los cambios de rumbo, que son las esquivas.",
  "No games with a mouse trail yet":
    "Aún no hay partidas con la estela del ratón",
  "Wardline records your mouse while you play. Play a game with the app open and it will show up here.":
    "Wardline graba tu ratón mientras juegas. Juega una partida con la app abierta y saldrá aquí.",
  "Your hand in your last game":
    "Tu mano en tu última partida",
  "Your hand in your last {n} games":
    "Tu mano en tus últimas {n} partidas",
  "Your median, with how the most recent game went underneath. Only the time your champion was alive counts. Efficiency is better higher and mouse still is better lower; the rest are your style, neither good nor bad.":
    "Tu mediana, con la última partida debajo. Solo cuenta el tiempo con tu campeón vivo. La eficiencia es mejor cuanto más alta y el ratón quieto cuanto más bajo; el resto es tu estilo, ni bueno ni malo.",
  "last game: {v}":
    "última partida: {v}",
  "Against DOPA · the 45° angle":
    "Frente a DOPA · el ángulo de 45°",
  "DOPA Tools only counts a movement order as good if it sends your champion along one of the four diagonals, with 18° of margin on each side. Your right clicks in fights are judged the same way here, measured from where your champion was in the video, not from the centre of the screen: your camera is unlocked and the centre isn't you.":
    "DOPA Tools solo da por buena una orden de movimiento si lleva a tu campeón por una de las cuatro diagonales, con 18° de margen a cada lado. Aquí se juzgan igual tus clics derechos en las peleas, medidos desde donde estaba tu campeón en el vídeo y no desde el centro de la pantalla: tu cámara va suelta y el centro no eres tú.",
  "To compare you, Wardline has to read where your champion was in the video of each game (about 15 minutes per game, in the background).":
    "Para compararte, Wardline tiene que leer dónde estaba tu campeón en el vídeo de cada partida (unos 15 minutos por partida, en segundo plano).",
  "Use «Read the video» on any game in the list below.":
    "Usa «Leer el vídeo» en cualquier partida de la lista de abajo.",
  "None of these games can be read right now: they need the video and Riot's data.":
    "Ahora mismo no se puede leer ninguna de estas partidas: hace falta el vídeo y los datos de Riot.",
  "Where you send your champion in fights. The shaded bands are DOPA's diagonals.":
    "Hacia dónde mandas a tu campeón en las peleas. Las franjas sombreadas son las diagonales de DOPA.",
  "On a diagonal":
    "En diagonal",
  "Share of your movement orders in fights that fall within 18° of a diagonal: what DOPA's «Evaluate 45° angle» accepts. A random click would land there 40% of the time.":
    "La parte de tus órdenes de movimiento en las peleas que cae a 18° o menos de una diagonal: lo que acepta «Evaluar ángulo 45°» de DOPA. Un clic al azar caería ahí el 40% de las veces.",
  "orders":
    "órdenes",
  "When you change direction":
    "Al cambiar de rumbo",
  "The same, only for orders that turn 60° or more from the previous one (less than 2 s before): those are the dodges.":
    "Lo mismo, solo con las órdenes que giran 60° o más respecto a la anterior (de menos de 2 s antes): esas son las esquivas.",
  "turns":
    "cambios de rumbo",
  "Purist mode":
    "Modo purista",
  "On a diagonal and within DOPA's 400 px ring (on a 1080p scale): the only clicks its purist mode moves you with.":
    "En diagonal y dentro del anillo de 400 px de DOPA (a escala de 1080p): los únicos clics con los que te mueve su modo purista.",
  "From 1 game with its video read.":
    "De 1 partida con el vídeo leído.",
  "From {n} games with their video read.":
    "De {n} partidas con el vídeo leído.",
  "Game by game":
    "Partida a partida",
  "DOPA 45°":
    "DOPA 45°",
  "Open this game on Your clicks":
    "Abrir esta partida en Tus clics",
  "alive":
    "vivo",
  "{n} of {total} orders in fights on a diagonal":
    "{n} de {total} órdenes en pelea en diagonal",
  "no fights read":
    "sin peleas leídas",
  "Reading the bars…":
    "Leyendo las barras…",
  "Reading… {p}":
    "Leyendo… {p}",
  "It needs the video and Riot's data.":
    "Hace falta el vídeo y los datos de Riot.",
};

export default clics;
