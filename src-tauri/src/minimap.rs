//! Posiciones densas leídas del minimapa del vídeo.
//!
//! La API de Riot da **una posición por minuto**. Esto da **dos por segundo**,
//! detectadas con un modelo entrenado sobre el propio minimapa
//! (`models/minimap_icons.onnx`, ver [`leer_video`]; antes lo hacía
//! `python_scripts/minimap_positions.py`). Es la única fuente que puede decir
//! qué pasó *entre* minutos, y por eso arregla lo que quedaba cojo: la duración
//! de los tramos de presión, que sin esto era sólo una cota inferior.
//!
//! Rendimiento medido sobre partidas que no se usaron para entrenar: ve el 75%
//! de los iconos, y de lo que señala el 99% es real. El equipo sale del color
//! del aro (96% de los iconos) — no hace falta saber qué campeón es cada uno
//! para responder "cuántos rivales tenía encima". Ojo: el aro dice ALIADO
//! (azul) o RIVAL (rojo), no lado del mapa; ver [`Positions::from_json`].
//!
//! Es **opcional**: si el fichero no existe, todo sigue funcionando con la
//! estimación a partir de la API. Nunca debe ser un requisito, porque depende de
//! tener el vídeo.

use serde::Deserialize;
use std::path::Path;

/// Un icono detectado, ya en coordenadas de juego.
#[derive(Debug, Clone, Deserialize)]
pub struct Icon {
    pub x: f64,
    pub y: f64,
    /// 100 o 200. `None` si el aro no se pudo leer con confianza.
    pub team: Option<i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sample {
    /// Segundos de **vídeo**.
    pub t: f64,
    pub icons: Vec<Icon>,
    /// Recuadro de la cámara `[x_min, y_min, x_max, y_max]` en coordenadas de
    /// juego, si el detector lo encontró. Sólo en ficheros medidos desde el
    /// 2026-10-07 (`camera: 1` en la cabecera); ver [`camara_de`].
    #[serde(default)]
    pub cam: Option<[f64; 4]>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Positions {
    pub fps: f64,
    pub video_offset: f64,
    pub self_participant_id: i32,
    pub self_team_id: i32,
    pub samples: Vec<Sample>,
    /// Cómo se escribió `team`. `"ally_ring"`: ya traducido a 100/200 sabiendo
    /// que el aro azul es tu equipo. Ausente: ficheros anteriores al
    /// 2026-10-07, que ponían azul = 100 a secas.
    #[serde(default)]
    pub team_from: Option<String>,
    /// Recorte del vídeo del que salen las coordenadas, `[x0, x1, y0, y1]`.
    /// Ausente: ficheros de antes del 2026-10-19, medidos con [`RECT_FIJO`].
    #[serde(default)]
    pub rect: Option<[f64; 4]>,
}

// ------------------------------------------------------------ recorte

/// Dónde está el minimapa en el vídeo: `(x0, x1, y0, y1)` en fracciones del
/// fotograma. El vídeo es el recorte de la ventana del juego, así que son las
/// mismas fracciones que en pantalla.
pub type Rect = (f64, f64, f64, f64);

/// El recorte de siempre: el HUD de la máquina de desarrollo (MinimapScale=3,
/// a la derecha, 2560×1440). Igual que `MINIMAPA` en `camera_input.rs`.
pub const RECT_FIJO: Rect = (0.787, 0.995, 0.622, 0.972);

/// Cuatro números finitos dentro del fotograma, con `x0 < x1` y `y0 < y1`. La
/// misma regla que aplicaban los scripts (`rect_minimapa`); uno que no la
/// cumple se cambia por [`RECT_FIJO`].
pub fn rect_valido(r: Rect) -> bool {
    let (x0, x1, y0, y1) = r;
    [x0, x1, y0, y1].iter().all(|v| v.is_finite())
        && 0.0 <= x0
        && x0 < x1
        && x1 <= 1.0
        && 0.0 <= y0
        && y0 < y1
        && y1 <= 1.0
}

/// El recorte del minimapa en el vídeo de una partida.
///
/// Sale de los ajustes del juego guardados en la partida (o del override de
/// Ajustes), igual que el rectángulo de los clics: un cliente con otro
/// `MinimapScale` o con el minimapa volteado lo tiene en otro sitio. Las
/// partidas sin ajustes guardados caen en el rectángulo heredado, que a la
/// escala de siempre es [`RECT_FIJO`].
pub fn rect_de(meta: &crate::storage::MatchMetadata) -> Rect {
    crate::camera_input::Calibracion::actual().rect(meta)
}

/// El principio de un fichero de análisis: lo que los scripts escriben antes
/// que las muestras (`minimap_positions.json`, `oleadas.json`). Basta un KB y
/// no hace falta leer varios megas para saber cómo se midió.
pub fn cabecera(ruta: &Path) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(ruta).ok()?;
    let mut buf = [0u8; 1024];
    let n = f.read(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf[..n]).into_owned())
}

/// El recorte con el que se midió un fichero, leído de su cabecera.
///
/// Sin `rect` es de antes del 2026-10-19 y se midió con [`RECT_FIJO`]. `None`
/// si lo trae y no se entiende: no se sabe de dónde salen sus coordenadas.
/// Sólo se mira lo que va antes de las muestras, que no traen esa clave.
pub fn rect_medido(cabecera: &str) -> Option<Rect> {
    let fin = ["\"samples\"", "\"frames\""].iter().filter_map(|k| cabecera.find(k)).min();
    let cab = &cabecera[..fin.unwrap_or(cabecera.len())];
    let Some(i) = cab.find("\"rect\"") else { return Some(RECT_FIJO) };
    let resto = &cab[i..];
    let (a, b) = (resto.find('[')?, resto.find(']')?);
    let v: Vec<f64> = resto
        .get(a + 1..b)?
        .split(',')
        .map(|s| s.trim().parse::<f64>())
        .collect::<Result<_, _>>()
        .ok()?;
    let r = match v[..] {
        [x0, x1, y0, y1] => (x0, x1, y0, y1),
        _ => return None,
    };
    rect_valido(r).then_some(r)
}

/// ¿Se midió este fichero con el recorte que toca hoy a la partida?
///
/// Uno medido con otro recorte no está mal escrito: sus coordenadas son de
/// otro trozo del vídeo. Pasa con las partidas de un cliente que se midieron
/// antes de leer sus ajustes del juego, o al cambiar la escala forzada en
/// Ajustes. A escala 3 (la de las partidas de siempre) el recorte nuevo es
/// [`RECT_FIJO`] salvo el último bit, y [`crate::camera_input::mismo_rect`]
/// no los separa: esas partidas no se vuelven a medir.
pub fn mismo_recorte(cabecera: &str, rect: Rect) -> bool {
    // Con un recorte que no vale se mide con el fijo: compararlo tal cual
    // pediría volver a medir en cada pasada.
    let rect = if rect_valido(rect) { rect } else { RECT_FIJO };
    rect_medido(cabecera).is_some_and(|r| crate::camera_input::mismo_rect(r, rect))
}

/// [`mismo_recorte`] de un fichero contra el recorte de su partida. Sin la
/// partida no hay con qué comparar y se da por bueno: volver a medir un vídeo
/// que no se puede situar no arregla nada.
pub fn medido_con_su_recorte(ruta: &Path, match_id: &str) -> bool {
    let Some(cab) = cabecera(ruta) else { return false };
    // Ligera: el estado del lote lo pregunta para toda la biblioteca, y la
    // estela del ratón son varios megas por partida que aquí no hacen falta.
    match crate::storage::metadata_ligera(match_id) {
        Some(meta) => mismo_recorte(&cab, rect_de(&meta)),
        None => true,
    }
}

/// Cuánto puede moverse alguien por segundo sin romper la física del juego.
/// Velocidad base ~400, más margen para destellos y desplazamientos.
const VELOCIDAD_MAX: f64 = 1800.0;

/// Cuánto se aguanta sin ver el icono antes de dar el rastro por perdido.
/// El detector ve el 75%, así que uno de cada cuatro fotogramas no trae el tuyo;
/// abandonar al primer fallo dejaba el seguimiento en la mitad de las muestras.
const HUECO_MAX: f64 = 3.0;

/// A qué distancia de la posición interpolada de la API se acepta un icono al
/// retomar un rastro perdido. Holgado a propósito: esa interpolación arrastra
/// ~940 unidades de error, y no hace falta acertar el punto, sólo elegir entre
/// los aliados que hay en pantalla.
const RESCATE_MAX: f64 = 2500.0;

/// Cuánto más lejos tiene que estar el segundo candidato para dar por bueno el
/// primero al retomar un rastro.
const MARGEN_RESCATE: f64 = 1200.0;

/// Parámetros del camino entre anclajes, medidos escondiendo minutos de la
/// API (`seguimiento_en_mis_partidas`).
///
/// Muestras que se pueden saltar sin ver tu icono (15 s a 2 Hz): al salir de
/// la fuente el detector llega a pasar más de 4 s sin ver a nadie, y con un
/// límite de 4 s tu camino real quedaba cortado.
const SALTO_MAX: usize = 30;
/// Coste por muestra saltada.
const PENALIZA_HUECO: f64 = 300.0;
/// Velocidad de andar normal (u/s). Lo que la supere se cobra `PESO_EXCESO`
/// veces: sin esto el camino se quedaba en un compañero y "saltaba" de vuelta.
const ANDAR: f64 = 500.0;
const PESO_EXCESO: f64 = 20.0;
/// Recargo por cada 1.000 u que separan un icono del centro de la cámara (con
/// tope en `CAMARA_TOPE`). Suave a propósito: el usuario mira otras partes del
/// mapa ~9 veces por minuto y durante ese segundo la cámara no está sobre él.
///
/// Medido (2026-10-07, 16 partidas re-medidas con el recuadro): minutos de la
/// API escondidos con el rastro en otro icono 41 % → 3,5 %; en tus muertes
/// 19 % → 0 %. Con 150 la precisión es igual y la cobertura baja (67 % frente
/// a 72 %); con 75 suben los fallos (6,8 %); con 1.000 el camino se salta
/// casi todo cuando miras a otra parte.
const PESO_CAMARA: f64 = 100.0;
const CAMARA_TOPE: f64 = 4000.0;
fn clave_ms(sec: f64) -> i64 {
    (sec * 1000.0).round() as i64
}

/// Las posiciones exactas de un participante, una por minuto.
pub fn anclas_de(tl: &crate::riot_api::TimelineDto, pid: i32) -> Vec<(f64, f64, f64)> {
    let k = pid.to_string();
    tl.info
        .frames
        .iter()
        .filter_map(|f| {
            let p = f.participantFrames.get(&k)?.position.as_ref()?;
            Some((f.timestamp as f64 / 1000.0, p.x as f64, p.y as f64))
        })
        .collect()
}

/// Dónde estaba el jugador en un instante, según el vídeo.
#[derive(Debug, Clone, Copy)]
pub struct Fix {
    /// Segundos de **partida** (ya sin el desplazamiento del vídeo).
    pub sec: f64,
    pub x: f64,
    pub y: f64,
    /// Si en ese instante coincidió con una posición exacta de la API.
    pub anchored: bool,
}

/// Dónde estaría alguien según la API, interpolando entre los dos minutos que
/// rodean el instante. `None` si cae fuera del rango con anclas.
pub(crate) fn interpolar(anclas: &[(f64, f64, f64)], sec: f64) -> Option<(f64, f64)> {
    let antes = anclas.iter().rev().find(|(t, _, _)| *t <= sec)?;
    let despues = anclas.iter().find(|(t, _, _)| *t >= sec)?;
    if (despues.0 - antes.0).abs() < 1e-6 {
        return Some((antes.1, antes.2));
    }
    let f = (sec - antes.0) / (despues.0 - antes.0);
    Some((
        antes.1 + (despues.1 - antes.1) * f,
        antes.2 + (despues.2 - antes.2) * f,
    ))
}

impl Positions {
    /// Carga las posiciones de una partida, si se procesó su vídeo.
    pub fn load(match_id: &str) -> Option<Self> {
        let ruta = crate::storage::get_match_dir(match_id).join("minimap_positions.json");
        let raw = std::fs::read_to_string(ruta).ok()?;
        Self::from_json(&raw)
    }

    /// Parsea un `minimap_positions.json` dejando `team` en teamId de verdad.
    ///
    /// En el minimapa el aro azul es SIEMPRE tu equipo y el rojo el rival,
    /// juegues en el lado que juegues. El detector anterior traducía azul = 100
    /// sin más, así que en las partidas de lado rojo (14 de 26 el 2026-10-07)
    /// el rastro seguía a un rival como si fueras tú —a 3.000-5.000 u de tu
    /// posición exacta de la API, frente a 89 en lado azul— y la presión
    /// contaba aliados como rivales. Los ficheros viejos se corrigen aquí, al
    /// leerlos, sin reprocesar el vídeo.
    pub fn from_json(raw: &str) -> Option<Self> {
        let mut p: Self = serde_json::from_str(raw).ok()?;
        if p.team_from.is_none() && p.self_team_id == 200 {
            for i in p.samples.iter_mut().flat_map(|s| s.icons.iter_mut()) {
                i.team = i.team.map(|t| if t == 100 { 200 } else { 100 });
            }
        }
        p.team_from = Some("ally_ring".into());
        Some(p)
    }

    /// El recorte del vídeo donde viven estas coordenadas. Sobre él se pinta la
    /// estela: con otro, los puntos caerían desplazados.
    pub fn recorte(&self) -> Rect {
        self.rect
            .map(|[x0, x1, y0, y1]| (x0, x1, y0, y1))
            .filter(|r| rect_valido(*r))
            .unwrap_or(RECT_FIJO)
    }

    /// Sigue al jugador grabado a lo largo de la partida.
    ///
    /// Entre cada dos minutos exactos de la API se busca el CAMINO de iconos
    /// aliados que une las dos posiciones con movimientos posibles (camino
    /// mínimo en un grafo de muestras). Lo de antes —propagar por continuidad
    /// desde el último minuto— se enganchaba a un compañero cuando salíais
    /// juntos y no se soltaba: medido escondiendo minutos de la API, en el
    /// 49 % de ellos el rastro estaba sobre otro icono. Un compañero que sale
    /// contigo no acaba donde la API dice que estabas un minuto después, así
    /// que su camino no conecta y se descarta solo.
    ///
    /// Donde no hay camino (iconos perdidos demasiado tiempo), o pasado el
    /// último minuto, se usa la pasada por continuidad de siempre.
    ///
    /// Medido (2026-10-07, 26 partidas): escondiendo la mitad de los minutos
    /// de la API, el rastro caía sobre otro icono en el 49 % de ellos con lo
    /// de antes y en el 38 % con esto (error típico 1.382 → 158 u); con todos
    /// los minutos y tus muertes como verdad, 31 % → 24 %. Lo que queda son
    /// sobre todo peleas en grupo: sin saber qué icono eres tú, el camino
    /// más corto a veces pasa por el grupo. Probado y DESCARTADO: seguir
    /// también a los 4 compañeros con sus minutos de la API y penalizar los
    /// iconos "suyos" — empeora (46-62 %), porque sus rastros fallan igual y
    /// te roban tu icono. Lo que lo arreglaría de verdad es saber qué icono
    /// eres (el recuadro blanco de la cámara, o el retrato), y eso exige
    /// volver a medir los vídeos.
    pub fn follow(&self, anclas: &[(f64, f64, f64)]) -> Vec<Fix> {
        self.follow_con(anclas)
    }

    /// Centro de la cámara en cada muestra que lo tiene, por tiempo (ms).
    ///
    /// Junto al borde del mapa el recuadro sale cortado y su centro aparente
    /// se va hacia dentro: se reconstruye desde el lado que sí se ve con el
    /// tamaño típico del recuadro en ESTA partida (la mediana de los que no
    /// tocan el borde; depende de la resolución y del zoom).
    fn centros_de_camara(&self) -> std::collections::HashMap<i64, (f64, f64)> {
        const MARGEN: f64 = 150.0;
        const MAPA: f64 = 14870.0;
        let enteras: Vec<[f64; 4]> = self
            .samples
            .iter()
            .filter_map(|s| s.cam)
            .filter(|c| c[0] > MARGEN && c[1] > MARGEN && c[2] < MAPA - MARGEN && c[3] < MAPA - MARGEN)
            .collect();
        if enteras.len() < 10 {
            return Default::default();
        }
        let mediana = |mut v: Vec<f64>| {
            v.sort_by(|a, b| a.total_cmp(b));
            v[v.len() / 2]
        };
        let ancho = mediana(enteras.iter().map(|c| c[2] - c[0]).collect());
        let alto = mediana(enteras.iter().map(|c| c[3] - c[1]).collect());
        let eje = |lo: f64, hi: f64, lado: f64| {
            if lo <= MARGEN && hi - lo < lado * 0.9 {
                hi - lado / 2.0
            } else if hi >= MAPA - MARGEN && hi - lo < lado * 0.9 {
                lo + lado / 2.0
            } else {
                (lo + hi) / 2.0
            }
        };
        self.samples
            .iter()
            .filter_map(|s| {
                let c = s.cam?;
                Some((clave_ms(s.t - self.video_offset), (eje(c[0], c[2], ancho), eje(c[1], c[3], alto))))
            })
            .collect()
    }

    fn follow_con(&self, anclas: &[(f64, f64, f64)]) -> Vec<Fix> {
        let mut anclas: Vec<(f64, f64, f64)> = anclas.to_vec();
        anclas.sort_by(|a, b| a.0.total_cmp(&b.0));
        let respaldo = self.follow_pass(&anclas, false);
        let mut out: Vec<Fix> = Vec::new();
        let cubierto = |a: f64, b: f64, out: &mut Vec<Fix>, tramo: Option<Vec<Fix>>| {
            match tramo {
                Some(t) => out.extend(t),
                None => out.extend(respaldo.iter().filter(|f| f.sec > a && f.sec < b).copied()),
            }
        };
        let camaras = self.centros_de_camara();
        let primera = anclas.first().map(|a| a.0).unwrap_or(f64::INFINITY);
        cubierto(f64::NEG_INFINITY, primera, &mut out, None);
        for par in anclas.windows(2) {
            let tramo = self.camino(par[0], par[1], &camaras);
            cubierto(par[0].0, par[1].0, &mut out, tramo);
        }
        if let Some(ultima) = anclas.last() {
            // El propio instante del anclaje y lo que venga después.
            out.extend(respaldo.iter().filter(|f| f.sec >= ultima.0 - 0.5).copied());
        }
        out.sort_by(|a, b| a.sec.total_cmp(&b.sec));
        out.dedup_by(|a, b| (a.sec - b.sec).abs() < 1e-6);
        out
    }

    /// Camino mínimo de iconos aliados entre dos anclajes exactos de la API.
    ///
    /// Nodos: (muestra, icono aliado). Aristas hacia los iconos de las
    /// `SALTO_MAX` muestras siguientes cuyo salto cabe en la velocidad máxima
    /// (o que caen en tu fuente: volver a base o reaparecer es un salto
    /// legítimo). Coste: la distancia recorrida más una penalización por cada
    /// muestra en la que tu icono no se vio. Incluye el instante de los dos
    /// anclajes. `None` si no hay camino.
    fn camino(
        &self,
        a: (f64, f64, f64),
        b: (f64, f64, f64),
        camaras: &std::collections::HashMap<i64, (f64, f64)>,
    ) -> Option<Vec<Fix>> {
        let (salto_max, penaliza_hueco, andar, peso_exceso) = (SALTO_MAX, PENALIZA_HUECO, ANDAR, PESO_EXCESO);
        let peso_camara = PESO_CAMARA;
        let holgura = 300.0;
        let fuente = if self.self_team_id == 100 { (400.0, 400.0) } else { (14400.0, 14450.0) };
        let en_fuente = |x: f64, y: f64| (x - fuente.0).hypot(y - fuente.1) <= 1800.0;

        // Muestras del tramo con sus iconos aliados. Las de los extremos se
        // sustituyen por la posición exacta de la API: el camino tiene que
        // salir y llegar ahí.
        let mut capas: Vec<(f64, Vec<(f64, f64)>)> = vec![(a.0, vec![(a.1, a.2)])];
        // Recargo de cada icono por estar lejos de donde mira la cámara.
        let mut recargo: Vec<Vec<f64>> = vec![vec![0.0]];

        for s in &self.samples {
            let sec = s.t - self.video_offset;
            if sec <= a.0 + 0.25 || sec >= b.0 - 0.25 {
                continue;
            }
            let ic: Vec<(f64, f64)> = s
                .icons
                .iter()
                .filter(|i| i.team == Some(self.self_team_id))
                .map(|i| (i.x, i.y))
                .collect();
            let cam = camaras.get(&clave_ms(sec));
            recargo.push(
                ic.iter()
                    .map(|(x, y)| {
                        cam.map(|(cx, cy)| peso_camara * (cx - x).hypot(cy - y).min(CAMARA_TOPE) / 1000.0)
                            .unwrap_or(0.0)
                    })
                    .collect(),
            );
            capas.push((sec, ic));
        }
        capas.push((b.0, vec![(b.1, b.2)]));
        recargo.push(vec![0.0]);

        let n = capas.len();
        // coste[i][k], previo[i][k] = (capa, icono)
        let mut coste: Vec<Vec<f64>> = capas.iter().map(|c| vec![f64::INFINITY; c.1.len()]).collect();
        let mut previo: Vec<Vec<Option<(usize, usize)>>> = capas.iter().map(|c| vec![None; c.1.len()]).collect();
        coste[0][0] = 0.0;
        for i in 0..n {
            for k in 0..capas[i].1.len() {
                let c0 = coste[i][k];
                if !c0.is_finite() {
                    continue;
                }
                let (t0, (x0, y0)) = (capas[i].0, capas[i].1[k]);
                for j in (i + 1)..(i + 1 + salto_max).min(n) {
                    let dt = capas[j].0 - t0;
                    for (q, &(x1, y1)) in capas[j].1.iter().enumerate() {
                        let d = (x1 - x0).hypot(y1 - y0);
                        let fuente_ok = en_fuente(x1, y1);
                        if d > VELOCIDAD_MAX * dt + holgura && !fuente_ok {
                            continue;
                        }
                        let exceso = if fuente_ok { 0.0 } else { (d - andar * dt - holgura).max(0.0) };
                        let c = c0 + d.min(3000.0) + peso_exceso * exceso + penaliza_hueco * (j - i - 1) as f64 + recargo[j][q];
                        if c < coste[j][q] {
                            coste[j][q] = c;
                            previo[j][q] = Some((i, k));
                        }
                    }
                }
            }
        }
        if !coste[n - 1][0].is_finite() {
            return None;
        }
        let mut camino = Vec::new();
        let mut cur = Some((n - 1, 0usize));
        while let Some((i, k)) = cur {
            let (x, y) = capas[i].1[k];
            camino.push(Fix { sec: capas[i].0, x, y, anchored: i == 0 || i == n - 1 });
            cur = previo[i][k];
        }
        camino.reverse();
        // El extremo final es el principio del tramo siguiente: no se repite.
        camino.pop();
        Some(camino)
    }

    /// Una pasada del seguimiento: hacia delante o (`atras`) desde el final.
    fn follow_pass(&self, anclas: &[(f64, f64, f64)], atras: bool) -> Vec<Fix> {
        let mut out = Vec::new();
        let mut actual: Option<(f64, f64)> = None;
        let mut visto = if atras { f64::INFINITY } else { 0.0f64 };
        let muestras: Box<dyn Iterator<Item = &Sample>> =
            if atras { Box::new(self.samples.iter().rev()) } else { Box::new(self.samples.iter()) };

        for s in muestras {
            let sec = s.t - self.video_offset;
            let aliados: Vec<&Icon> = s
                .icons
                .iter()
                .filter(|i| i.team == Some(self.self_team_id))
                .collect();
            if aliados.is_empty() {
                continue;
            }

            // ¿Hay una posición exacta de la API para este instante? Manda ella.
            if let Some((_, ax, ay)) = anclas.iter().find(|(t, _, _)| (t - sec).abs() <= 0.5) {
                let mejor = aliados
                    .iter()
                    .min_by(|a, b| {
                        let da = (a.x - ax).powi(2) + (a.y - ay).powi(2);
                        let db = (b.x - ax).powi(2) + (b.y - ay).powi(2);
                        da.total_cmp(&db)
                    })
                    .unwrap();
                actual = Some((mejor.x, mejor.y));
                visto = sec;
                out.push(Fix { sec, x: mejor.x, y: mejor.y, anchored: true });
                continue;
            }

            let dt = (sec - visto).abs();
            if dt > HUECO_MAX {
                actual = None;
            }

            // Rescate: si se perdió el rastro, se retoma con la posición que da
            // la API interpolada entre los dos minutos que rodean el instante.
            //
            // Como POSICIÓN esa interpolación es mala (~940 unidades de error),
            // pero aquí sólo sirve para **elegir entre los iconos aliados que ya
            // están en pantalla**, y eso lo resuelve de sobra. Sin esto el
            // rastro se rompía en cada pelea y no volvía: siete de diecisiete
            // tramos de presión tenían menos de la mitad de cobertura, y tres
            // menos del 10%, así que el vídeo no podía opinar sobre ellos.
            if actual.is_none() {
                if let Some((ix, iy)) = interpolar(anclas, sec) {
                    let mut d: Vec<(f64, &&Icon)> = aliados
                        .iter()
                        .map(|a| (((a.x - ix).powi(2) + (a.y - iy).powi(2)).sqrt(), a))
                        .collect();
                    d.sort_by(|a, b| a.0.total_cmp(&b.0));
                    // El candidato tiene que ser inequívoco. En una pelea tienes
                    // compañeros al lado, y con 940 unidades de error la API no
                    // distingue entre tú y el de al lado: coger al más cercano
                    // sin más ponía "tu" posición encima de un aliado, y con
                    // ella los rivales salían lejos. Medido: las muertes que
                    // seguían cayendo dentro de su tramo bajaban de 9/9 a 5/9.
                    let claro = d[0].0 <= RESCATE_MAX
                        && d.get(1).is_none_or(|(seg, _)| seg - d[0].0 >= MARGEN_RESCATE);
                    if claro {
                        let m = d[0].1;
                        actual = Some((m.x, m.y));
                        visto = sec;
                        out.push(Fix { sec, x: m.x, y: m.y, anchored: false });
                        continue;
                    }
                }
            }

            let Some((px, py)) = actual else { continue };
            let mejor = aliados
                .iter()
                .min_by(|a, b| {
                    let da = (a.x - px).powi(2) + (a.y - py).powi(2);
                    let db = (b.x - px).powi(2) + (b.y - py).powi(2);
                    da.total_cmp(&db)
                })
                .unwrap();
            let d = ((mejor.x - px).powi(2) + (mejor.y - py).powi(2)).sqrt();
            // El radio admisible crece con el hueco: si hace dos segundos que no
            // se te ve, pudiste recorrer el doble.
            if d > VELOCIDAD_MAX * dt.max(0.5) {
                continue; // ninguno encaja: se espera, no se abandona
            }
            actual = Some((mejor.x, mejor.y));
            visto = sec;
            out.push(Fix { sec, x: mejor.x, y: mejor.y, anchored: false });
        }
        if atras {
            out.reverse();
        }
        out
    }

    /// Aliados dentro del radio en ese instante, contados del vídeo. Incluye
    /// tu propio icono si está en el radio: quien llama lo descuenta.
    pub fn allies_near(&self, sec: f64, x: f64, y: f64, radio: f64) -> Option<usize> {
        let t_video = sec + self.video_offset;
        let s = self
            .samples
            .iter()
            .min_by(|a, b| (a.t - t_video).abs().total_cmp(&(b.t - t_video).abs()))?;
        if (s.t - t_video).abs() > 1.0 {
            return None;
        }
        Some(
            s.icons
                .iter()
                .filter(|i| i.team == Some(self.self_team_id))
                .filter(|i| ((i.x - x).powi(2) + (i.y - y).powi(2)).sqrt() <= radio)
                .count(),
        )
    }

    /// Rivales dentro del radio en ese instante, contados del vídeo.
    ///
    /// A diferencia del estimador, aquí no hay incertidumbre que ponderar: o el
    /// icono está o no está. Devuelve `None` si no hay muestra cerca de ese
    /// instante, para que quien llama sepa que tiene que caer a la estimación.
    pub fn enemies_near(&self, sec: f64, x: f64, y: f64, radio: f64) -> Option<usize> {
        let t_video = sec + self.video_offset;
        let s = self
            .samples
            .iter()
            .min_by(|a, b| (a.t - t_video).abs().total_cmp(&(b.t - t_video).abs()))?;
        if (s.t - t_video).abs() > 1.0 {
            return None;
        }
        Some(
            s.icons
                .iter()
                .filter(|i| i.team.is_some() && i.team != Some(self.self_team_id))
                .filter(|i| ((i.x - x).powi(2) + (i.y - y).powi(2)).sqrt() <= radio)
                .count(),
        )
    }
}


// ------------------------------------------------------------ el detector
//
// Lo que hacía `python_scripts/minimap_positions.py`, con la misma aritmética:
// el mismo ffmpeg y los mismos fotogramas, el mismo modelo ONNX (ahora con
// `ort`, ver `crate::onnx`) con la misma entrada, el mismo NMS, el mismo aro y
// el mismo recuadro de la cámara, y el mismo JSON byte a byte. Lo de OpenCV
// sale de `crate::cv`.
//
// El script caía a `ultralytics` (torch) si el modelo no era `.onnx`; eso sólo
// existía en la máquina de desarrollo y la app siempre le pasaba el `.onnx`,
// así que no se porta. Tampoco `--sin-reanudar` ni `--fps`/`--conf`, que la
// app nunca pasaba.

/// Lado del mapa en unidades de juego: las coordenadas del recorte se escalan
/// a esto.
const MAPA: f64 = 14870.0;
/// Lado de la entrada del modelo. Fijo porque se exportó sin ejes espaciales
/// dinámicos.
const IMGSZ: usize = 416;
/// Muestras por segundo de vídeo.
const FPS: f64 = 2.0;
/// Confianza mínima de una detección.
const CONF: f32 = 0.25;
/// Solape a partir del cual dos detecciones son el mismo icono (como
/// `ultralytics`).
const IOU_MAX: f32 = 0.7;
/// Fotogramas por pasada del modelo.
const LOTE: usize = 32;
/// Muestras entre volcados del fichero parcial.
const PARCIAL_CADA: usize = 200;

// `equipo_de` y `camara_de` se ajustaron con el minimapa a escala 3 (el de la
// máquina de desarrollo), en vídeos de 1080p (recorte de 378 px de alto) y de
// 1440p (504 px). En los dos dan lo mismo: 98-99 % de iconos con equipo y
// 95-97 % de muestras con cámara en las 26 partidas. Un minimapa más pequeño
// tenía dos píxeles fijos que dejaban de valer: el radio del aro y el umbral
// de blanco. Ahora salen de la escala, y a escala 3 dan lo de siempre (medido
// reduciendo 600 recortes reales de 10 partidas al tamaño de cada escala).
const ALTO_AJUSTE: (f64, f64) = (378.0, 504.0);
const RADIO_ARO: f64 = 9.0;
/// Lado del minimapa a escala 2 respecto a escala 3 (469 / 563 px en 1440p).
const ESCALA_2: f64 = 0.833;

/// `round(v, d)` de Python: redondeo decimal exacto, al par en el empate.
fn redondear(v: f64, d: usize) -> f64 {
    format!("{v:.d$}").parse().unwrap_or(v)
}

/// `repr` de un `float` de Python, que es como lo escribe `json.dump`. Igual
/// que el de `crate::hud`.
fn json_float(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let e = format!("{:e}", v.abs());
    let (mantisa, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digitos: String = mantisa.chars().filter(|c| *c != '.').collect();
    let signo = if v.is_sign_negative() { "-" } else { "" };
    if (-4..16).contains(&exp) {
        let (ent, frac) = if exp >= 0 {
            let p = exp as usize + 1;
            let ent = if digitos.len() >= p { digitos[..p].to_string() } else { format!("{digitos:0<p$}") };
            (ent, digitos.get(p..).unwrap_or("").to_string())
        } else {
            ("0".to_string(), format!("{}{digitos}", "0".repeat((-exp - 1) as usize)))
        };
        format!("{signo}{ent}.{}", if frac.is_empty() { "0" } else { &frac })
    } else {
        let m = if digitos.len() > 1 { format!("{}.{}", &digitos[..1], &digitos[1..]) } else { digitos };
        format!("{signo}{m}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
    }
}

/// Lado del minimapa respecto al de escala 3, sacado del recorte.
///
/// El marco escala con el lado (`camera_input::minimapa_rect`), así que el
/// alto del recorte en fracción de pantalla es proporcional al lado. Con el
/// recorte fijo sale 1 exacto; se redondea para que el de una partida nueva a
/// escala 3, que difiere en el último bit, también.
fn escala_minimapa(r: Rect) -> f64 {
    redondear((r.3 - r.2) / (RECT_FIJO.3 - RECT_FIJO.2), 6)
}

/// Radio al que se muestrea el aro en un recorte de `alto` píxeles.
///
/// El aro mide un 1,7 % del alto del recorte. Los 9 px de siempre crecen con
/// el minimapa (`escala`): con 9 px fijos a escala 1 el equipo se EQUIVOCABA,
/// porque a esa distancia ya se muestrea el río o el fondo. Se acota a la
/// proporción radio/alto que se ajustó (9 px en 378 y en 504): en 4K, 9 px
/// caerían dentro del retrato.
fn radio_aro(alto: usize, escala: f64) -> f64 {
    let alto = alto as f64;
    (RADIO_ARO * escala).max(RADIO_ARO * alto / ALTO_AJUSTE.1).min(RADIO_ARO * alto / ALTO_AJUSTE.0)
}

/// `(cos, sin)` de 0°, 12°, … 348°, con los radianes como `np.radians`
/// (`ángulo · (π/180)`).
fn giro() -> &'static [(f64, f64); 30] {
    static G: std::sync::OnceLock<[(f64, f64); 30]> = std::sync::OnceLock::new();
    G.get_or_init(|| {
        std::array::from_fn(|k| {
            let a = (12 * k) as f64 * (std::f64::consts::PI / 180.0);
            (a.cos(), a.sin())
        })
    })
}

/// teamId (100/200) según el aro del icono centrado en `(cx, cy)`, o `None`
/// si no está claro.
///
/// En el minimapa el aro azul es SIEMPRE tu equipo y el rojo el rival, juegues
/// en el lado que juegues. Se muestrea el anillo y no el centro: el interior
/// es el retrato del campeón y su color no dice nada del bando. Las dos
/// vueltas de fuera crecen con el radio.
fn equipo_de(fr: &[u8], ancho: usize, alto: usize, (cx, cy): (f64, f64), mi_equipo: i32, radio: f64) -> Option<i32> {
    let paso = radio / RADIO_ARO; // 1 px a escala 3
    let (mut azul, mut rojo) = (0, 0);
    for r in [radio, radio + paso, radio + 2.0 * paso] {
        for &(c, s) in giro() {
            // `int()` de Python: hacia el cero.
            let (x, y) = ((cx + r * c) as i64, (cy + r * s) as i64);
            if !(0 <= x && x < ancho as i64 && 0 <= y && y < alto as i64) {
                continue;
            }
            let [h, s, v] = crate::cv::hsv_en(fr, y as usize * ancho + x as usize);
            if s < 90 || v < 70 {
                continue;
            }
            if (85..=125).contains(&h) {
                azul += 1;
            } else if h <= 12 || h >= 165 {
                rojo += 1;
            }
        }
    }
    if azul + rojo < 4 {
        return None;
    }
    let rival = if mi_equipo == 100 { 200 } else { 100 };
    Some(if azul > rojo { mi_equipo } else { rival })
}

/// Lo que cuenta como blanco del recuadro de la cámara: (V mínimo, S máximo).
///
/// A escala 3, (190, 50) como siempre. El trazo es de 1-2 px y en un minimapa
/// más pequeño se mezcla con el fondo; medido a escala 1, con (165, 65) la
/// cámara sale en el 99 % de las muestras que la tienen a escala 3. Entre
/// escala 3 y 2 se interpola.
fn umbral_blanco(escala: f64) -> (f64, f64) {
    let t = ((1.0 - escala) / (1.0 - ESCALA_2)).max(0.0).min(1.0);
    (190.0 - 25.0 * t, 50.0 + 15.0 * t)
}

/// El recuadro blanco de la cámara: `(x0, y0, x1, y1)` en píxeles del recorte.
///
/// Es la pista más fuerte de cuál de los iconos aliados eres TÚ (ver
/// `PESO_CAMARA`). El recuadro es un trazo de 1-2 px: se buscan líneas LARGAS
/// horizontales y verticales (los números de los temporizadores son trazos
/// cortos y la apertura los borra) y, de lo que quede, un MARCO —blanco en el
/// borde, vacío dentro— de un tamaño razonable. Junto al borde del mapa sale
/// cortado y se devuelve tal cual: [`Positions::centros_de_camara`] reconstruye
/// el centro. `None` si no se encuentra.
fn camara_de(fr: &[u8], ancho: usize, alto: usize, escala: f64) -> Option<(i64, i64, i64, i64)> {
    let (vmin, smax) = umbral_blanco(escala);
    // `cv2.inRange` pasa los límites a enteros con `cvRound` (al par).
    let a_u8 = |v: f64| v.round_ties_even().clamp(0.0, 255.0) as u8;
    let rango = ([0, 0, a_u8(vmin)], [180, a_u8(smax), 255]);
    let blanco: Vec<bool> =
        fr.chunks_exact(3).map(|p| crate::cv::en_rango(crate::cv::bgr_a_hsv(p[0], p[1], p[2]), rango)).collect();
    let lh = crate::cv::apertura(&blanco, ancho, alto, (ancho / 10).max(10), 1);
    let lv = crate::cv::apertura(&blanco, ancho, alto, 1, (alto / 14).max(8));
    let o: Vec<bool> = lh.iter().zip(&lv).map(|(a, b)| *a || *b).collect();
    let lineas = crate::cv::dilatacion(&o, ancho, alto, 3, 3);
    let (fa, fh) = (ancho as f64, alto as f64);
    let mut mejor: Option<crate::cv::Caja> = None;
    for (x, y, w, h) in crate::cv::contornos_externos(&lineas, ancho, alto) {
        let (wf, hf) = (w as f64, h as f64);
        if !(0.10 * fa <= wf && wf <= 0.6 * fa && 0.06 * fh <= hf && hf <= 0.5 * fh) {
            continue;
        }
        // `lineas[y+3:y+h-3, x+3:x+w-3].mean() / 255`, con el corte de Python.
        let (ys, xs) = ((y + 3) as usize..(y + h - 3).max(y + 3) as usize, (x + 3) as usize..(x + w - 3).max(x + 3) as usize);
        let n = ys.len() * xs.len();
        if n > 0 {
            let llenos = ys.flat_map(|yy| lineas[yy * ancho + xs.start..yy * ancho + xs.end].iter()).filter(|b| **b).count();
            if 255.0 * llenos as f64 / n as f64 / 255.0 > 0.35 {
                continue; // no es un marco: es una mancha blanca
            }
        }
        if mejor.is_none_or(|m| w * h > m.2 * m.3) {
            mejor = Some((x, y, w, h));
        }
    }
    let (x, y, w, h) = mejor?;
    Some((x as i64, y as i64, (x + w) as i64, (y + h) as i64))
}

/// Dónde va el recorte dentro de la entrada cuadrada del modelo.
///
/// Se respeta la proporción del recorte (unos 400×378) en vez de estirarlo a
/// un cuadrado: el modelo se entrenó con la entrada acolchada (gris 114), y
/// estirar deforma los iconos justo en el eje en que se distinguen del fondo.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Lienzo {
    esc: f64,
    nw: usize,
    nh: usize,
    px: usize,
    py: usize,
}

fn lienzo(ancho: usize, alto: usize) -> Lienzo {
    let lado = IMGSZ as f64;
    let esc = (lado / ancho as f64).min(lado / alto as f64);
    let nw = (ancho as f64 * esc).round_ties_even() as usize;
    let nh = (alto as f64 * esc).round_ties_even() as usize;
    Lienzo { esc, nw, nh, px: IMGSZ.saturating_sub(nw) / 2, py: IMGSZ.saturating_sub(nh) / 2 }
}

/// La entrada del modelo para un fotograma BGR `ancho × alto`, en `out`
/// (`3 × IMGSZ × IMGSZ`, RGB, planos): el recorte reducido con
/// `INTER_LINEAR` sobre el gris 114, cada byte entre 255 en `float`.
fn preparar(fr: &[u8], ancho: usize, alto: usize, lz: &Lienzo, out: &mut [f32]) {
    let r = crate::cv::resize_lineal(fr, ancho, alto, 3, lz.nw, lz.nh);
    let plano = IMGSZ * IMGSZ;
    for y in 0..IMGSZ {
        for x in 0..IMGSZ {
            let dentro = (lz.py..lz.py + lz.nh).contains(&y) && (lz.px..lz.px + lz.nw).contains(&x);
            let bgr = if dentro {
                let i = 3 * ((y - lz.py) * lz.nw + (x - lz.px));
                [r[i], r[i + 1], r[i + 2]]
            } else {
                [114; 3]
            };
            let i = y * IMGSZ + x;
            for c in 0..3 {
                out[c * plano + i] = bgr[2 - c] as f32 / 255.0;
            }
        }
    }
}

/// Quita detecciones repetidas del mismo icono, como `ultralytics`: de mayor a
/// menor confianza, fuera las que solapan más de [`IOU_MAX`] con una ya
/// guardada. Todo en `float`, como en numpy.
///
/// La versión anterior fusionaba por distancia entre centros (12 px, ~450
/// unidades) y borraba campeones de verdad en las peleas.
///
/// `cajas`: cx, cy, ancho, alto, confianza. Con dos confianzas iguales va antes
/// la primera; `np.argsort` no promete orden en el empate (y depende de la CPU).
fn nms(cajas: &[[f32; 5]]) -> Vec<(f32, f32)> {
    let mut orden: Vec<usize> = (0..cajas.len()).collect();
    orden.sort_by(|&a, &b| cajas[b][4].total_cmp(&cajas[a][4]));
    let lim: Vec<[f32; 5]> = cajas
        .iter()
        .map(|c| {
            let (x1, y1, x2, y2) = (c[0] - c[2] / 2.0, c[1] - c[3] / 2.0, c[0] + c[2] / 2.0, c[1] + c[3] / 2.0);
            [x1, y1, x2, y2, (x2 - x1) * (y2 - y1)]
        })
        .collect();
    let mut guardados = Vec::new();
    while let Some((&i, resto)) = orden.split_first() {
        guardados.push(i);
        let a = lim[i];
        orden = resto
            .iter()
            .copied()
            .filter(|&j| {
                let b = lim[j];
                let ancho = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
                let alto = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
                let inter = ancho * alto;
                inter / (a[4] + b[4] - inter + 1e-9) <= IOU_MAX
            })
            .collect();
    }
    guardados.into_iter().map(|i| (cajas[i][0], cajas[i][1])).collect()
}

/// Centros `(cx, cy)` en píxeles del recorte de las detecciones de una imagen
/// del lote, de la salida del modelo (YOLOv8: `(lote, 4 + clases, cajas)`; con
/// una clase, la fila 4 es la confianza). Se deshace el acolchado en `float`.
fn detecciones(salida: &crate::onnx::Tensor, k: usize, lz: &Lienzo) -> Vec<(f32, f32)> {
    let (forma, datos) = salida;
    let (filas, n) = (forma[1], forma[2]);
    let pred = &datos[k * filas * n..(k + 1) * filas * n];
    let esc = lz.esc as f32;
    let (px, py) = (lz.px as f32, lz.py as f32);
    let cajas: Vec<[f32; 5]> = (0..n)
        .filter(|&j| pred[4 * n + j] >= CONF)
        .map(|j| [(pred[j] - px) / esc, (pred[n + j] - py) / esc, pred[2 * n + j] / esc, pred[3 * n + j] / esc, pred[4 * n + j]])
        .collect();
    nms(&cajas)
}

/// Lo que va antes de las muestras en `minimap_positions.json`.
struct Cabecera {
    video_offset: f64,
    yo: i32,
    mi_equipo: i32,
    rect: Rect,
}

impl Cabecera {
    /// El fichero entero como lo escribe `json.dump` (con `", "` y `": "`).
    fn json(&self, muestras: &[Sample]) -> String {
        use std::fmt::Write;
        let r = self.rect;
        let mut o = format!(
            "{{\"fps\": {}, \"video_offset\": {}, \"self_participant_id\": {}, \"self_team_id\": {}, \"team_from\": \"ally_ring\", \"camera\": 1, \"rect\": [{}, {}, {}, {}], \"samples\": [",
            json_float(FPS),
            json_float(self.video_offset),
            self.yo,
            self.mi_equipo,
            json_float(r.0),
            json_float(r.1),
            json_float(r.2),
            json_float(r.3),
        );
        for (k, s) in muestras.iter().enumerate() {
            if k > 0 {
                o.push_str(", ");
            }
            let _ = write!(o, "{{\"t\": {}, \"icons\": [", json_float(s.t));
            for (q, i) in s.icons.iter().enumerate() {
                let team = i.team.map_or("null".to_string(), |t| t.to_string());
                let sep = if q > 0 { ", " } else { "" };
                let _ = write!(o, "{sep}{{\"x\": {}, \"y\": {}, \"team\": {team}}}", json_float(i.x), json_float(i.y));
            }
            o.push(']');
            if let Some(c) = s.cam {
                let _ = write!(o, ", \"cam\": [{}, {}, {}, {}]", c[0] as i64, c[1] as i64, c[2] as i64, c[3] as i64);
            }
            o.push('}');
        }
        o.push_str("]}");
        o
    }

    /// ¿Habla el parcial `j` del mismo vídeo y con los mismos parámetros? Con
    /// la igualdad de Python: `2 == 2.0`. Los de antes de `rect` se midieron
    /// con el recorte fijo.
    fn coincide(&self, j: &serde_json::Map<String, serde_json::Value>) -> bool {
        let num = |k: &str, v: f64| j.get(k).and_then(|x| x.as_f64()) == Some(v);
        let r = self.rect;
        let rect = match j.get("rect") {
            None => r == RECT_FIJO,
            Some(v) => v.as_array().is_some_and(|a| {
                a.len() == 4 && a.iter().zip([r.0, r.1, r.2, r.3]).all(|(x, y)| x.as_f64() == Some(y))
            }),
        };
        num("fps", FPS)
            && num("video_offset", self.video_offset)
            && num("self_participant_id", self.yo as f64)
            && num("self_team_id", self.mi_equipo as f64)
            && j.get("team_from").and_then(|v| v.as_str()) == Some("ally_ring")
            && num("camera", 1.0)
            && rect
    }
}

/// Muestras ya calculadas en una pasada anterior, si sirven.
///
/// El trabajo son minutos de vídeo entero; sin esto, cerrar la app a mitad lo
/// tiraba TODO. Se comprueba que el parcial hable del mismo vídeo y con los
/// mismos parámetros: si no, se ignora en vez de mezclar dos análisis. Uno
/// con muestras que no se entienden también (el script las habría copiado tal
/// cual, pero sólo él y esto escriben ese fichero).
fn reanudar(parcial: &Path, cab: &Cabecera) -> Vec<Sample> {
    let Some(serde_json::Value::Object(j)) =
        std::fs::read_to_string(parcial).ok().and_then(|r| serde_json::from_str(&r).ok())
    else {
        return Vec::new();
    };
    if !cab.coincide(&j) {
        return Vec::new();
    }
    match j.get("samples") {
        Some(v @ serde_json::Value::Array(_)) => serde_json::from_value(v.clone()).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Escribe de forma atómica: primero al lado (`.tmp`), luego se reemplaza.
/// Si la app se cierra durante el volcado, o está el de antes o el nuevo.
fn volcar(ruta: &Path, texto: &str) -> Result<(), String> {
    let mut tmp = ruta.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    std::fs::write(&tmp, texto).map_err(|e| format!("escribiendo {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, ruta).map_err(|e| format!("escribiendo {}: {e}", ruta.display()))
}

/// Qué leer y adónde escribirlo: lo que se le pasaba al script.
pub(crate) struct Lectura<'a> {
    pub ffmpeg: &'a str,
    pub video: &'a str,
    /// `minimap_positions.json`; el parcial va al lado (`.part`).
    pub salida: &'a Path,
    pub ancho: i64,
    pub alto: i64,
    /// Segundos de vídeo, para el progreso.
    pub duracion: Option<f64>,
    /// Recorte del minimapa; si no vale, [`RECT_FIJO`].
    pub rect: Rect,
    pub video_offset: f64,
    /// Tu participantId (1-10).
    pub yo: i32,
    /// Tu teamId: el aro azul es este.
    pub mi_equipo: i32,
}

/// El recorte del minimapa en píxeles: `(x0, y0, ancho, alto)`. `None` si
/// queda vacío.
///
/// ffmpeg redondea el recorte a dimensiones pares; leer filas del ancho
/// pedido en vez del emitido desplaza cada fila y deforma la imagen.
fn recorte(ancho: i64, alto: i64, rect: Rect) -> Option<(i64, i64, usize, usize)> {
    let (ww, hh) = (ancho as f64, alto as f64);
    let (x0, y0) = ((ww * rect.0) as i64, (hh * rect.2) as i64);
    let w = ((ww * rect.1) as i64 - x0).div_euclid(2) * 2;
    let h = ((hh * rect.3) as i64 - y0).div_euclid(2) * 2;
    (w > 0 && h > 0).then_some((x0, y0, w as usize, h as usize))
}

/// El filtro de ffmpeg que deja [`FPS`] recortes del minimapa por segundo.
fn filtro_de(d: crate::frames::Descodificacion, (x0, y0, w, h): (i64, i64, usize, usize)) -> String {
    let (elegir, recortar) = (format!("fps={}", json_float(FPS)), format!("crop={w}:{h}:{x0}:{y0}"));
    d.filtro(Some(&elegir), crate::frames::Bajada::Nv12, Some(&recortar)).unwrap_or_default()
}

/// Fotogramas del minimapa que ffmpeg va dejando mientras el modelo procesa un
/// lote. Sin ellos, ffmpeg se paraba en cada inferencia.
const COLA: usize = LOTE;

impl Lectura<'_> {
    /// El recorte que se usa: el de la partida o, si no vale, el fijo.
    fn rect_util(&self) -> Rect {
        if rect_valido(self.rect) {
            self.rect
        } else {
            log::warn!("minimapa: recorte no válido {:?}; se usa el fijo", self.rect);
            RECT_FIJO
        }
    }

    /// El vídeo leído de una vez para el minimapa y para otra salida (el HUD):
    /// la descodificación es lo que cuesta, y así se hace una sola.
    pub(crate) fn lanzar_con(
        &self,
        d: crate::frames::Descodificacion,
        otra: &crate::frames::Salida,
    ) -> std::io::Result<(crate::frames::Lector, crate::frames::Lector)> {
        let r = recorte(self.ancho, self.alto, self.rect_util())
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "recorte vacío"))?;
        let filtro = filtro_de(d, r);
        let mia = crate::frames::Salida { filtro: &filtro, ancho: r.2, alto: r.3, cola: COLA };
        crate::frames::Lector::lanzar_dos(self.ffmpeg, self.video, d.entrada(), &mia, otra, |linea| {
            let linea = String::from_utf8_lossy(linea);
            if !linea.trim().is_empty() {
                log::info!("minimapa y HUD: ffmpeg: {linea}");
            }
        })
    }
}

#[derive(Debug)]
pub(crate) enum FalloLectura {
    /// No se pudo lanzar ffmpeg.
    Lanzar(std::io::Error),
    /// ffmpeg falló (lo hecho queda en el parcial), el modelo falló o no se
    /// pudo escribir el resultado.
    Leer(String),
    /// Se pidió parar. Lo ya volcado se queda en el parcial.
    Parada,
}

/// Lo leído: muestras, iconos y cuántos con equipo.
#[derive(Debug)]
pub(crate) struct Resumen {
    pub muestras: usize,
    pub iconos: usize,
    pub con_equipo: usize,
}

/// La geometría de una pasada, la misma para todos los fotogramas.
struct Geometria {
    ancho: usize,
    alto: usize,
    lienzo: Lienzo,
    escala: f64,
    radio: f64,
    mi_equipo: i32,
}

/// Las muestras de un lote de fotogramas: el modelo sobre todos a la vez y,
/// por fotograma, el aro de cada icono y la cámara.
fn procesar_lote(
    lote: &[Vec<u8>],
    tiempos: &[f64],
    g: &Geometria,
    modelo: &mut crate::onnx::Modelo,
) -> Result<Vec<Sample>, String> {
    let por_imagen = 3 * IMGSZ * IMGSZ;
    let mut tensor = vec![0f32; lote.len() * por_imagen];
    let mut camaras = vec![None; lote.len()];
    // La entrada y la cámara de cada fotograma no dependen de las demás: se
    // reparten entre hilos. El modelo ya usa todos los núcleos por su cuenta.
    let hilos = std::thread::available_parallelism().map_or(1, |h| h.get()).clamp(1, 8);
    let por = lote.len().div_ceil(hilos).max(1);
    std::thread::scope(|s| {
        for ((fr, t), c) in lote.chunks(por).zip(tensor.chunks_mut(por * por_imagen)).zip(camaras.chunks_mut(por)) {
            s.spawn(move || {
                for (k, f) in fr.iter().enumerate() {
                    preparar(f, g.ancho, g.alto, &g.lienzo, &mut t[k * por_imagen..(k + 1) * por_imagen]);
                    c[k] = camara_de(f, g.ancho, g.alto, g.escala);
                }
            });
        }
    });
    let salidas = modelo.ejecutar(&[lote.len(), 3, IMGSZ, IMGSZ], &tensor)?;
    let salida = salidas.first().ok_or("el modelo no da salida")?;
    if salida.0.len() != 3 || salida.0[0] != lote.len() || salida.0[1] < 5 {
        return Err(format!("salida del modelo inesperada: {:?}", salida.0));
    }
    let (w, h) = (g.ancho as f64, g.alto as f64);
    let mut out = Vec::with_capacity(lote.len());
    for (k, (fr, &t)) in lote.iter().zip(tiempos).enumerate() {
        let icons = detecciones(salida, k, &g.lienzo)
            .into_iter()
            .map(|(cx, cy)| {
                let (cx, cy) = (cx as f64, cy as f64);
                Icon {
                    x: redondear(cx / w * MAPA, 1),
                    y: redondear((1.0 - cy / h) * MAPA, 1),
                    team: equipo_de(fr, g.ancho, g.alto, (cx, cy), g.mi_equipo, g.radio),
                }
            })
            .collect();
        // [x_min, y_min, x_max, y_max] en coordenadas de juego (y arriba).
        let cam = camaras[k].map(|(x0, y0, x1, y1)| {
            let a = |v: f64| v.round_ties_even();
            [a(x0 as f64 / w * MAPA), a((1.0 - y1 as f64 / h) * MAPA), a(x1 as f64 / w * MAPA), a((1.0 - y0 as f64 / h) * MAPA)]
        });
        out.push(Sample { t: redondear(t, 2), icons, cam });
    }
    Ok(out)
}

/// Lee el minimapa de un vídeo y deja `minimap_positions.json` en
/// `l.salida`, como hacía `minimap_positions.py`.
///
/// - Avisa del avance a `progreso` (0-99 tras cada lote si se sabe la
///   duración, y 100 al acabar).
/// - **Vuelca a medias** cada [`PARCIAL_CADA`] muestras en `<salida>.part` y
///   **reanuda** desde ahí: cerrar la app a mitad no tira lo hecho.
/// - `parar` se mira en cada fotograma; `lanzado` recibe el PID de ffmpeg
///   (matarlo corta la lectura).
/// - Si ffmpeg no acaba bien, lo hecho se vuelca al parcial y es un fallo:
///   una lectura cortada no se guarda como análisis completo.
/// - `lector` es el vídeo ya lanzado desde el principio
///   ([`Lectura::lanzar_con`]); sin él se lanza aquí. No se usa si hay un
///   parcial que retomar.
pub(crate) fn leer_video(
    l: &Lectura,
    modelo: &mut crate::onnx::Modelo,
    lector: Option<crate::frames::Lector>,
    parar: &dyn Fn() -> bool,
    lanzado: &mut dyn FnMut(u32),
    progreso: &mut dyn FnMut(i64),
) -> Result<Resumen, FalloLectura> {
    let rect = l.rect_util();
    let escala = escala_minimapa(rect);
    let Some(caja) = recorte(l.ancho, l.alto, rect) else {
        return Err(FalloLectura::Leer("recorte vacío".into()));
    };
    let (_, _, wu, hu) = caja;
    let g = Geometria { ancho: wu, alto: hu, lienzo: lienzo(wu, hu), escala, radio: radio_aro(hu, escala), mi_equipo: l.mi_equipo };

    let mut parcial = l.salida.as_os_str().to_owned();
    parcial.push(".part");
    let parcial = std::path::PathBuf::from(parcial);
    let cab = Cabecera { video_offset: l.video_offset, yo: l.yo, mi_equipo: l.mi_equipo, rect };
    let mut salida = reanudar(&parcial, &cab);
    // Se retoma en el fotograma siguiente al último guardado.
    let desde = salida.last().map_or(0.0, |s| s.t + 1.0 / FPS);
    if !salida.is_empty() {
        log::info!("minimapa: reanudando en {desde:.1}s ({} muestras ya hechas)", salida.len());
    }
    if parar() {
        return Err(FalloLectura::Parada);
    }

    let mut lector = match lector.filter(|_| desde == 0.0) {
        Some(lector) => lector,
        None => {
            let d = crate::frames::Descodificacion::de(l.ffmpeg, l.video);
            log::info!("minimapa: decodificando con {d:?}");
            let salto = format!("{desde:.3}");
            let mut entrada = d.entrada().to_vec();
            if desde > 0.0 {
                entrada.extend(["-ss", &salto]);
            }
            let filtro = filtro_de(d, caja);
            let peticion = crate::frames::Peticion {
                video: l.video,
                loglevel: "error",
                entrada: &entrada,
                filtro: Some(&filtro),
                salida: &[],
                pixel: crate::frames::Pixel::Bgr24,
                ancho: wu,
                alto: hu,
            };
            crate::frames::Lector::lanzar_con_cola(l.ffmpeg, &peticion, COLA, |linea| {
                let linea = String::from_utf8_lossy(linea);
                if !linea.trim().is_empty() {
                    log::info!("minimapa: ffmpeg: {linea}");
                }
            })
            .map_err(FalloLectura::Lanzar)?
        }
    };
    if let Some(pid) = lector.id() {
        lanzado(pid);
    }

    let (mut lote, mut tiempos): (Vec<Vec<u8>>, Vec<f64>) = (Vec::new(), Vec::new());
    let mut idx = 0usize;
    let mut ultimo_pct = -1;
    loop {
        if parar() {
            return Err(FalloLectura::Parada);
        }
        let mut buf = Vec::new();
        match lector.siguiente(&mut buf) {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) => return Err(FalloLectura::Leer(format!("leyendo fotogramas: {e}"))),
        }
        lote.push(buf);
        tiempos.push(desde + idx as f64 / FPS);
        idx += 1;
        if lote.len() >= LOTE {
            let hechas = salida.len();
            salida.extend(procesar_lote(&lote, &tiempos, &g, modelo).map_err(FalloLectura::Leer)?);
            lote.drain(..).for_each(|b| lector.devolver(b));
            tiempos.clear();
            if let Some(dur) = l.duracion.filter(|d| *d > 0.0) {
                let pct = ((100.0 * (desde + idx as f64 / FPS) / dur) as i64).min(99);
                if pct != ultimo_pct {
                    ultimo_pct = pct;
                    progreso(pct);
                }
            }
            if salida.len() / PARCIAL_CADA != hechas / PARCIAL_CADA {
                volcar(&parcial, &cab.json(&salida)).map_err(FalloLectura::Leer)?;
            }
        }
    }
    if parar() {
        return Err(FalloLectura::Parada);
    }
    if !lote.is_empty() {
        salida.extend(procesar_lote(&lote, &tiempos, &g, modelo).map_err(FalloLectura::Leer)?);
    }

    // Que ffmpeg haya terminado bien es lo que separa "el vídeo se acabó" de
    // "el vídeo se rompió". Si falla, lo hecho se queda en el parcial y la
    // próxima pasada lo retoma.
    //
    // Antes de esperar a ffmpeg se olvida su PID: en cuanto termine, Windows
    // puede dárselo a otro proceso, y una cancelación tardía lo mataría con
    // `taskkill`. La marca de cancelado basta para parar lo que quede.
    lanzado(0);
    let estado = lector.terminar().map_err(|e| FalloLectura::Leer(format!("esperando a ffmpeg: {e}")))?;
    if !estado.success() {
        volcar(&parcial, &cab.json(&salida)).map_err(FalloLectura::Leer)?;
        let codigo = estado.code().map_or("?".to_string(), |c| c.to_string());
        return Err(FalloLectura::Leer(format!(
            "ffmpeg terminó con código {codigo}: el vídeo se leyó a medias ({} muestras guardadas para reanudar)",
            salida.len()
        )));
    }
    volcar(l.salida, &cab.json(&salida)).map_err(FalloLectura::Leer)?;
    if parcial.exists() {
        let _ = std::fs::remove_file(&parcial);
    }
    progreso(100);
    let iconos = salida.iter().map(|s| s.icons.len()).sum();
    let con_equipo = salida.iter().flat_map(|s| &s.icons).filter(|i| i.team.is_some()).count();
    Ok(Resumen { muestras: salida.len(), iconos, con_equipo })
}

//// En qué punto está el procesado del vídeo de una partida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Estado {
    /// Ya hay posiciones densas: los tramos de presión salen medidos.
    Hecha,
    /// Se está procesando ahora mismo.
    EnCurso,
    /// Se puede procesar, pero nadie lo ha pedido.
    Falta,
    /// No hay con qué: falta el vídeo, los datos de Riot con los que situarlo,
    /// o el detector (modelo y ONNX Runtime) en esta instalación.
    NoDisponible,
}

/// Una pasada en marcha.
#[derive(Default)]
struct Trabajo {
    /// PID del ffmpeg que lee el vídeo. 0 mientras se está lanzando.
    pid: u32,
    /// Lo paró el usuario. Sin esto, cancelar se veía igual que fallar: el
    /// proceso muere con código de error y el aviso decía "el análisis falló".
    cancelado: bool,
}

/// Partidas que se están procesando ahora mismo.
///
/// Existe porque el guardia de "¿ya está el JSON?" no basta: el fichero no
/// aparece hasta el final, así que entrar y salir de la pestaña dos veces
/// lanzaba dos pasadas sobre el mismo vídeo de 4 GB.
fn en_curso() -> &'static std::sync::Mutex<std::collections::HashMap<String, Trabajo>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, Trabajo>>> =
        std::sync::OnceLock::new();
    M.get_or_init(Default::default)
}

/// Ruta del modelo, o `None` si esta instalación no lo trae o le falta ONNX
/// Runtime ([`crate::onnx::dll`]).
fn recursos(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    // El modelo viaja como recurso empaquetado; la ruta relativa sólo se usa
    // como último recurso en desarrollo. Este proyecto ya se ha roto antes en
    // instalaciones limpias por rutas fijas.
    //
    // En ONNX, no en `.pt`, y no es un detalle de formato: `.pt` obliga a
    // `ultralytics`, que arrastra torch —dos gigas— y sólo existe en el
    // entorno de entreno. Esto estuvo apuntando a `.venv-train` y por tanto
    // **no funcionaba para nadie más que en esta máquina**.
    let modelo = crate::cv_analyzer::resolve_resource(app, "models/minimap_icons.onnx")
        .unwrap_or_else(|| Path::new("models/minimap_icons.onnx").to_path_buf());
    (modelo.exists() && crate::onnx::dll(app).is_some()).then_some(modelo)
}

/// Ruta del JSON de posiciones densas de una partida.
pub fn ruta(match_id: &str) -> std::path::PathBuf {
    crate::storage::get_match_dir(match_id).join("minimap_positions.json")
}

/// ¿Se midió con el detector actual (el que guarda el recuadro de la cámara) y
/// con el recorte que toca a la partida?
///
/// Los ficheros de antes del 2026-10-07 no traen la cámara, y sin ella el
/// rastro cae en otro icono ~40 % de las veces frente a ~3 % (ver
/// `PESO_CAMARA`). Siguen valiendo —todo funciona con ellos—, pero el lote los
/// vuelve a medir. Uno medido con otro recorte (ver [`mismo_recorte`]) tiene
/// las coordenadas de otro trozo del vídeo, y también se vuelve a medir.
pub fn es_actual(match_id: &str) -> bool {
    con_camara(match_id) && medido_con_su_recorte(&ruta(match_id), match_id)
}

/// ¿Se midió ya con el detector que lee el recuadro de la cámara? Una
/// desactualizada que lo tiene lo está sólo por el recorte.
pub fn con_camara(match_id: &str) -> bool {
    cabecera(&ruta(match_id)).is_some_and(|c| c.contains("\"camera\""))
}

/// Ruta del volcado a medias, que es lo que permite reanudar.
fn ruta_parcial(match_id: &str) -> std::path::PathBuf {
    crate::storage::get_match_dir(match_id).join("minimap_positions.json.part")
}

pub fn estado(app: &tauri::AppHandle, match_id: &str) -> Estado {
    if ruta(match_id).exists() {
        return Estado::Hecha;
    }
    if en_curso()
        .lock()
        .map(|m| m.contains_key(match_id))
        .unwrap_or(false)
    {
        return Estado::EnCurso;
    }
    if hay_con_que(match_id) && recursos(app).is_some() {
        Estado::Falta
    } else {
        Estado::NoDisponible
    }
}

/// Si esta partida tiene lo que el script necesita: el vídeo, los dos ficheros
/// de Riot y el desplazamiento del vídeo.
///
/// Se comprueba entero a propósito. Antes bastaba con que existiera el vídeo, y
/// eso ofrecía el botón en partidas sin sincronizar donde el script muere en la
/// primera línea: el usuario pulsaba, esperaba, y recibía "el análisis falló".
fn hay_con_que(match_id: &str) -> bool {
    let Ok(meta) = crate::storage::get_match_metadata(match_id) else {
        return false;
    };
    meta.video_offset.is_some()
        && Path::new(&meta.video_path).exists()
        && crate::storage::get_raw_match_path(match_id).exists()
        && crate::storage::get_timeline_path(match_id).exists()
}

/// Cuánto se avanzó en pasadas anteriores, en tanto por ciento.
///
/// Sirve para que la barra no arranque de cero cuando el trabajo viene de
/// antes: lo que hay guardado no se repite.
pub fn avance_guardado(match_id: &str) -> Option<f64> {
    let raw = std::fs::read_to_string(ruta_parcial(match_id)).ok()?;
    let p: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let ultimo = p.get("samples")?.as_array()?.last()?.get("t")?.as_f64()?;
    let meta = crate::storage::get_match_metadata(match_id).ok()?;
    let dur = meta.game_duration as f64 + meta.video_offset.unwrap_or(0.0);
    (dur > 0.0).then(|| (ultimo / dur * 100.0).clamp(0.0, 99.0))
}

/// Detiene el procesado de una partida, si lo hay. Lo ya calculado se conserva:
/// el parcial sigue en disco y la próxima pasada lo retoma.
pub fn cancelar(match_id: &str) {
    let pid = en_curso().lock().ok().and_then(|mut m| {
        let t = m.get_mut(match_id)?;
        t.cancelado = true;
        Some(t.pid)
    });
    // Si el HUD se está leyendo con el mismo ffmpeg, para con él.
    crate::hud::parar_compartida(match_id);
    let Some(pid) = pid.filter(|p| *p != 0) else {
        return;
    };
    // El ffmpeg que lee el vídeo: al morir, la lectura se queda sin fotogramas
    // y el bucle ve la marca de parada.
    let _ = crate::proc::hide_console(std::process::Command::new("taskkill").args([
        "/F",
        "/T",
        "/PID",
        &pid.to_string(),
    ]))
    .output();
}

/// Un lote de partidas procesándose una detrás de otra.
///
/// Existe porque la presión absorbida solo se MIDE en las partidas con
/// minimapa procesado; en el resto se estima con la API, que medido contra el
/// vídeo solo acierta la mitad de los episodios. Procesar de una en una desde el
/// reproductor dejaba 12 de 26 partidas del usuario sin
/// medir. El lote las encadena: una a la vez, porque dos pasadas en paralelo se
/// pelean por la misma GPU y el mismo disco sin terminar antes.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Lote {
    pub total: usize,
    pub hechas: usize,
    pub fallidas: usize,
    /// La que se está procesando ahora.
    pub actual: Option<String>,
    pub activo: bool,
}

fn lote() -> &'static std::sync::Mutex<Option<Lote>> {
    static L: std::sync::OnceLock<std::sync::Mutex<Option<Lote>>> = std::sync::OnceLock::new();
    L.get_or_init(Default::default)
}

static LOTE_PARAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// El lote en marcha lo lanzó la app, no el usuario: se aparta si hay partida.
static LOTE_SOLO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static EN_PARTIDA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Las que han fallado en esta sesión: el análisis automático no las reintenta
/// tras cada partida (a mano sí se puede).
fn fallidas() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static F: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> = std::sync::OnceLock::new();
    F.get_or_init(Default::default)
}

/// Mide con el vídeo la partida que acaba de terminar y las que quedaron
/// pendientes, sin que nadie lo pida. A mano no se hacía: 0 de 35 partidas.
///
/// Con una partida en marcha no empieza, y si empieza una se para
/// ([`empieza_partida`]): el juego necesita la máquina. Lo hecho se conserva y
/// sigue al acabar la siguiente.
pub fn analizar_sola(app: &tauri::AppHandle) {
    use std::sync::atomic::Ordering::SeqCst;
    if !crate::storage::load_config().analyze_after_game || EN_PARTIDA.load(SeqCst) {
        return;
    }
    if let Err(e) = lanzar(app, true) {
        log::warn!("minimapa: no se pudo analizar sola la partida: {e}");
    }
    // Pudo empezar otra entre la comprobación y el lanzamiento.
    if EN_PARTIDA.load(SeqCst) {
        empieza_partida();
    }
}

/// Empieza una partida: el lote que se lanzó solo se para. El del usuario no.
pub fn empieza_partida() {
    use std::sync::atomic::Ordering::SeqCst;
    EN_PARTIDA.store(true, SeqCst);
    if LOTE_SOLO.load(SeqCst) && estado_lote().is_some_and(|l| l.activo) {
        log::info!("minimapa: empieza una partida; el análisis automático se para");
        // Parar llama a `taskkill` y lo espera: fuera del hilo del monitor.
        std::thread::spawn(parar_lote);
    }
}

pub fn acaba_partida() {
    EN_PARTIDA.store(false, std::sync::atomic::Ordering::SeqCst);
}

/// Partidas propias y sincronizadas que se pueden procesar y aún no lo están,
/// de la más nueva a la más vieja.
pub fn pendientes(app: &tauri::AppHandle) -> Vec<String> {
    let mut ms: Vec<crate::storage::MatchMetadata> = crate::storage::load_all_matches()
        .into_iter()
        .filter(|m| !m.is_vod && m.riot_match_id.is_some())
        .collect();
    ms.sort_by(|a, b| b.date.cmp(&a.date));
    ms.into_iter()
        .filter(|m| estado(app, &m.id) == Estado::Falta)
        .map(|m| m.id)
        .collect()
}

/// Partidas ya medidas con el detector anterior (sin el recuadro de la
/// cámara) o con otro recorte, que se pueden volver a medir, de la más nueva a
/// la más vieja.
pub fn desactualizadas(app: &tauri::AppHandle) -> Vec<String> {
    if recursos(app).is_none() {
        return Vec::new();
    }
    let mut ms: Vec<crate::storage::MatchMetadata> = crate::storage::load_all_matches()
        .into_iter()
        .filter(|m| !m.is_vod && m.riot_match_id.is_some())
        .collect();
    ms.sort_by(|a, b| b.date.cmp(&a.date));
    ms.into_iter()
        .filter(|m| ruta(&m.id).exists() && !es_actual(&m.id) && hay_con_que(&m.id))
        .map(|m| m.id)
        .collect()
}

pub fn estado_lote() -> Option<Lote> {
    lote().lock().ok().and_then(|l| l.clone())
}

/// Lanza el lote con todas las pendientes. Si ya hay uno en marcha, lo devuelve.
pub fn lanzar_lote(app: &tauri::AppHandle) -> Result<Lote, String> {
    lanzar(app, false)
}

fn lanzar(app: &tauri::AppHandle, solo: bool) -> Result<Lote, String> {
    use tauri::Emitter;
    {
        let l = lote().lock().map_err(|_| "estado interno corrupto")?;
        if let Some(l) = l.as_ref().filter(|l| l.activo) {
            // Pedido a mano, el que iba solo pasa a ser del usuario.
            if !solo {
                LOTE_SOLO.store(false, std::sync::atomic::Ordering::SeqCst);
            }
            return Ok(l.clone());
        }
    }
    // Primero las que no tienen nada medido; luego las del detector anterior;
    // luego las que sólo esperan a que se lea su HUD (ver `crate::hud`).
    let mut ids = pendientes(app);
    ids.extend(desactualizadas(app));
    for id in crate::hud::pendientes(app)
        .into_iter()
        .chain(crate::oleadas::pendientes(app))
        .chain(crate::barras::pendientes(app))
    {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if solo {
        if let Ok(f) = fallidas().lock() {
            ids.retain(|id| !f.contains(id));
        }
    }
    LOTE_SOLO.store(solo, std::sync::atomic::Ordering::SeqCst);
    let inicial = Lote { total: ids.len(), activo: !ids.is_empty(), ..Default::default() };
    *lote().lock().map_err(|_| "estado interno corrupto")? = Some(inicial.clone());
    if ids.is_empty() {
        return Ok(inicial);
    }
    LOTE_PARAR.store(false, std::sync::atomic::Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        let publicar = |app: &tauri::AppHandle| {
            if let Some(l) = estado_lote() {
                let _ = app.emit("minimap_batch", l);
            }
        };
        for id in ids {
            if LOTE_PARAR.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            if let Ok(mut l) = lote().lock() {
                if let Some(l) = l.as_mut() {
                    l.actual = Some(id.clone());
                }
            }
            publicar(&app);
            if !(ruta(&id).exists() && es_actual(&id)) {
                let lanzado = procesar_en_hilo(&app, &id, false).is_ok();
                // Espera a que termine (el hilo de `spawn_processing` se quita del
                // registro al acabar, bien o mal).
                while lanzado
                    && en_curso().lock().map(|m| m.contains_key(&id)).unwrap_or(false)
                {
                    std::thread::sleep(std::time::Duration::from_millis(1000));
                }
            }
            // Las oleadas: segundos, sólo fotogramas clave.
            if !LOTE_PARAR.load(std::sync::atomic::Ordering::SeqCst) && crate::oleadas::falta(&app, &id) {
                if let Err(e) = crate::oleadas::procesar(&app, &id) {
                    log::warn!("lote: oleadas de {id}: {e}");
                }
            }
            // La vida y los efectos, del mismo vídeo (bloquea hasta acabar).
            if !LOTE_PARAR.load(std::sync::atomic::Ordering::SeqCst) && crate::hud::falta(&app, &id) {
                if let Err(e) = crate::hud::procesar(&app, &id) {
                    log::warn!("lote: HUD de {id}: {e}");
                }
            }
            // Las barras sobre los campeones, en las peleas y las pulsaciones:
            // va detrás del HUD porque las peleas salen de él.
            if !LOTE_PARAR.load(std::sync::atomic::Ordering::SeqCst) && crate::barras::falta(&app, &id) {
                if let Err(e) = crate::barras::procesar(&app, &id, &|| LOTE_PARAR.load(std::sync::atomic::Ordering::SeqCst)) {
                    log::warn!("lote: barras de {id}: {e}");
                }
            }
            let parado = LOTE_PARAR.load(std::sync::atomic::Ordering::SeqCst);
            if let Ok(mut l) = lote().lock() {
                if let Some(l) = l.as_mut() {
                    if es_actual(&id)
                        && !crate::hud::falta(&app, &id)
                        && !crate::oleadas::falta(&app, &id)
                        && !crate::barras::falta(&app, &id)
                    {
                        l.hechas += 1;
                    } else if !parado {
                        l.fallidas += 1;
                        if let Ok(mut f) = fallidas().lock() {
                            f.insert(id.clone());
                        }
                    }
                }
            }
            publicar(&app);
        }
        if let Ok(mut l) = lote().lock() {
            if let Some(l) = l.as_mut() {
                l.activo = false;
                l.actual = None;
            }
        }
        publicar(&app);
    });
    Ok(inicial)
}

/// Para el lote: la partida en curso se corta (su parcial se conserva) y no se
/// empieza ninguna más.
pub fn parar_lote() {
    LOTE_PARAR.store(true, std::sync::atomic::Ordering::SeqCst);
    if let Some(actual) = estado_lote().and_then(|l| l.actual) {
        cancelar(&actual);
        crate::hud::cancelar(&actual);
    }
}

/// Para todo lo que esté procesándose. Se llama al salir de la app.
///
/// Sin esto, al cerrar la app quedaba un ffmpeg invisible leyendo un vídeo de
/// 4 GB, sin ventana que cerrar ni botón que pulsar. Matarlo aquí cuesta como
/// mucho el último tramo sin volcar —el parcial se conserva y la siguiente
/// pasada lo retoma.
pub fn cancelar_todo() {
    let ids: Vec<String> = en_curso()
        .lock()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    for id in ids {
        cancelar(&id);
    }
    crate::hud::cancelar_todo();
}

/// Lanza el procesado del vídeo de una partida para extraer posiciones densas.
///
/// Tarda minutos por partida (descodificar el vídeo es casi todo), así que va
/// en un hilo aparte y avisa del avance por el evento `minimap_progress` (0-100, y -1 si
/// falla).
///
/// **Ya no se dispara solo.** Antes lo lanzaba el abrir la pestaña de Impacto, y
/// como el proceso salía con consola propia, cerrar esa ventana negra mataba el
/// trabajo justo antes de que escribiera nada: a la visita siguiente vuelta a
/// empezar, y otra ventana. Ahora lo pide el usuario, se ve avanzar, se puede
/// parar y lo hecho no se pierde.
///
/// Corre en Rust ([`leer_video`]) con el ONNX Runtime empaquetado, por CPU.
/// Antes lanzaba `minimap_positions.py`, y si en la máquina existía el entorno
/// de entreno (`onnxruntime-gpu`) usaba ese Python con CUDA: eso sólo
/// abarataba el modelo (4,2 s → 0,2 s por 320 fotogramas), no la descodificación
/// del vídeo, que es casi todo el tiempo, y sólo existía en la máquina de
/// desarrollo. Ya no hay Python que elegir.
///
/// Si a la partida también le falta el HUD (`crate::hud`), se lee en la misma
/// pasada, y con él las barras de las peleas: descodificar el vídeo dos veces
/// costaba el doble.
pub fn spawn_processing(app: &tauri::AppHandle, match_id: &str) -> Result<(), String> {
    procesar_en_hilo(app, match_id, true)
}

/// `con_barras`: al acabar, leer también las barras si el HUD ha salido de
/// esta pasada. El lote no lo pide porque las lee él.
fn procesar_en_hilo(app: &tauri::AppHandle, match_id: &str, con_barras: bool) -> Result<(), String> {
    if ruta(match_id).exists() && es_actual(match_id) {
        return Ok(()); // ya procesada con el detector actual
    }
    {
        let mut curso = en_curso().lock().map_err(|_| "estado interno corrupto")?;
        if curso.contains_key(match_id) {
            return Ok(()); // ya se está haciendo
        }
        // El hueco se reserva ANTES de lanzar nada: si dos peticiones llegan a la
        // vez, la segunda ve la reserva de la primera. El PID se rellena luego.
        curso.insert(match_id.to_string(), Trabajo::default());
    }

    let soltar = |id: &str| {
        if let Ok(mut c) = en_curso().lock() {
            c.remove(id);
        }
    };

    let Some(modelo) = recursos(app) else {
        soltar(match_id);
        return Err("Esta instalación no trae el detector de minimapa.".into());
    };
    let Ok(meta) = crate::storage::get_match_metadata(match_id) else {
        soltar(match_id);
        return Err("No se encuentra la partida.".into());
    };
    if !Path::new(&meta.video_path).exists() {
        soltar(match_id);
        return Err("El vídeo de esta partida ya no está.".into());
    }
    if !hay_con_que(match_id) {
        soltar(match_id);
        return Err(
            "Esta partida no está sincronizada con Riot: sin sus datos no se puede situar lo que se ve en el minimapa."
                .into(),
        );
    }

    // Quién eres lo sabe la app: el script comparaba el nombre visible del
    // campeón con el id de Riot y moría con «Maestro Yi» o «K'Sante». Tu
    // equipo es el de tu participante en la partida de Riot.
    let Some((yo, mi_equipo)) = crate::storage::load_raw_match(match_id)
        .and_then(|raw| serde_json::from_str::<crate::riot_api::MatchDto>(&raw).ok())
        .and_then(|m| {
            let yo = crate::jugador::participant_id(&meta, &m.info.participants)?;
            Some((yo, m.info.participants.get(usize::try_from(yo - 1).ok()?)?.teamId))
        })
    else {
        soltar(match_id);
        return Err("No se sabe cuál de los diez jugadores eres en esta partida.".into());
    };

    // El ffmpeg EMPAQUETADO, no el del PATH, y la resolución de la cabecera
    // (`proc::video_info`): `ffprobe` ni se empaqueta.
    let ffmpeg = crate::proc::ffmpeg(app);
    let (w, h, dur) =
        crate::proc::video_info(&ffmpeg, &meta.video_path).unwrap_or((1920.0, 1080.0, None));
    let duracion = dur.unwrap_or(meta.game_duration as f64 + meta.video_offset.unwrap_or(0.0));
    let rect = rect_de(&meta);
    let video_offset = meta.video_offset.unwrap_or(0.0);
    let video = meta.video_path.clone();
    let id = match_id.to_string();
    let app = app.clone();
    std::thread::spawn(move || {
        use tauri::Emitter;
        // Si algo dentro entra en pánico, la partida no puede quedarse "en
        // curso" para siempre: el lote esperaría sin fin y la barra se
        // quedaría congelada. Se quita y se avisa del fallo (-1).
        let (id_guardia, app_guardia) = (id.clone(), app.clone());
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {

        log::info!("minimapa: procesando el vídeo de {id}");
        // El script también leía el timeline (y moría si no se entendía).
        let preparado = std::fs::read_to_string(crate::storage::get_timeline_path(&id))
            .ok()
            .and_then(|r| serde_json::from_str::<serde::de::IgnoredAny>(&r).ok())
            .ok_or_else(|| "el timeline de Riot no se puede leer".to_string())
            .and_then(|_| crate::onnx::iniciar_app(&app))
            .and_then(|_| crate::onnx::cargar(&modelo));
        let mut modelo = match preparado {
            Ok(m) => m,
            Err(e) => {
                log::warn!("minimapa: no se pudo empezar {id}: {e}");
                if let Ok(mut c) = en_curso().lock() {
                    c.remove(&id);
                }
                let _ = app.emit("minimap_progress", (id.clone(), -1.0));
                return;
            }
        };

        let salida = ruta(&id);
        let lectura = Lectura {
            ffmpeg: &ffmpeg,
            video: &video,
            salida: &salida,
            ancho: w as i64,
            alto: h as i64,
            // Con dos decimales, como se le pasaba al script.
            duracion: format!("{duracion:.2}").parse().ok(),
            rect,
            video_offset,
            yo,
            mi_equipo,
        };
        let parar = || en_curso().lock().ok().and_then(|m| m.get(&id).map(|t| t.cancelado)).unwrap_or(false);
        let mut lanzado = |pid: u32| {
            if let Some(t) = en_curso().lock().ok().as_mut().and_then(|c| c.get_mut(&id)) {
                t.pid = pid;
            }
        };
        let mut progreso = |pct: i64| {
            let _ = app.emit("minimap_progress", (id.clone(), pct as f64));
        };
        // El HUD, en la misma pasada si también falta. Con un parcial del
        // minimapa no: la lectura no empieza por el principio.
        let encargo = (!ruta_parcial(&id).exists() && crate::hud::falta(&app, &id))
            .then(|| crate::hud::encargar(&app, &id).inspect_err(|e| log::warn!("hud: {id}: {e}")).ok().flatten())
            .flatten();
        let mut hud = None;
        let mut lector = None;
        if let Some(encargo) = encargo {
            let d = crate::frames::Descodificacion::de(&ffmpeg, &video);
            let filtro = encargo.filtro(d);
            match lectura.lanzar_con(d, &encargo.salida(&filtro)) {
                Ok((del_minimapa, del_hud)) => {
                    log::info!("minimapa: {id} en la misma lectura que el HUD ({d:?})");
                    lector = Some(del_minimapa);
                    let app = app.clone();
                    hud = Some(std::thread::spawn(move || encargo.leer(&app, Some(del_hud))));
                }
                Err(e) => log::warn!("minimapa: {id}: no se pudo leer junto al HUD ({e}); van por separado"),
            }
        }
        let r = leer_video(&lectura, &mut modelo, lector, &parar, &mut lanzado, &mut progreso);
        // El HUD acaba con el mismo ffmpeg. Se espera antes de dar la partida
        // por terminada: el lote mira entonces qué le falta.
        let hud_leido = hud.is_some_and(|h| match h.join() {
            Ok(Ok(())) => true,
            Ok(Err(e)) => {
                log::warn!("hud: {id}: {e}");
                false
            }
            Err(_) => {
                log::error!("hud: pánico leyendo {id}");
                false
            }
        });

        let cancelado = en_curso()
            .lock()
            .ok()
            .and_then(|mut c| c.remove(&id))
            .map(|t| t.cancelado)
            .unwrap_or(false);
        if cancelado {
            // Parada pedida: no es un fallo y no se avisa como tal. Lo calculado
            // sigue en el parcial y la próxima pasada lo retoma.
            log::info!("minimapa: {id} parada por el usuario");
            return;
        }
        let ok = match r {
            Ok(res) => {
                log::info!(
                    "minimapa: {id} lista: {} muestras, {} iconos ({:.1} por muestra), con equipo por el aro {}/{} ({:.0}%)",
                    res.muestras,
                    res.iconos,
                    res.iconos as f64 / res.muestras.max(1) as f64,
                    res.con_equipo,
                    res.iconos,
                    100.0 * res.con_equipo as f64 / res.iconos.max(1) as f64
                );
                true
            }
            Err(FalloLectura::Lanzar(e)) => {
                log::warn!("minimapa: no se pudo lanzar ffmpeg para {id}: {e}");
                false
            }
            Err(FalloLectura::Leer(e)) => {
                log::warn!("minimapa: falló {id}: {e}");
                false
            }
            Err(FalloLectura::Parada) => {
                log::warn!("minimapa: {id} parada sin marca de cancelación");
                false
            }
        };
        // -1 = terminó mal. La interfaz lo distingue de "voy por el 40%" para no
        // dejar una barra congelada como único aviso de que algo se rompió.
        let _ = app.emit(
            "minimap_progress",
            (id.clone(), if ok { 100.0 } else { -1.0 }),
        );
        if con_barras && hud_leido {
            crate::hud::barras_detras(&app, &id);
        }
        }));
        if r.is_err() {
            log::error!("minimapa: pánico procesando {id_guardia}");
            if let Ok(mut c) = en_curso().lock() {
                c.remove(&id_guardia);
            }
            let _ = app_guardia.emit("minimap_progress", (id_guardia, -1.0));
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fichero(self_team: i32, marca: &str) -> String {
        format!(
            r#"{{"fps":2.0,"video_offset":0.0,"self_participant_id":7,"self_team_id":{self_team}{marca},
               "samples":[{{"t":1.0,"icons":[{{"x":1.0,"y":1.0,"team":100}},{{"x":2.0,"y":2.0,"team":200}},{{"x":3.0,"y":3.0,"team":null}}]}}]}}"#
        )
    }

    fn equipos(p: &Positions) -> Vec<Option<i32>> {
        p.samples[0].icons.iter().map(|i| i.team).collect()
    }

    /// Lo que daba `minimap_positions.py` con las mismas entradas (apuntado
    /// del script): `radio_aro`, `umbral_blanco` y `escala_minimapa`.
    #[test]
    fn geometria_del_aro_y_del_blanco_como_el_script() {
        assert_eq!(escala_minimapa(RECT_FIJO), 1.0);
        assert_eq!(escala_minimapa((0.1, 0.2, 0.6, 0.97)), 1.057143);
        for (e, r378, r504, umbral) in [
            (1.0, 9.0, 9.0, (190.0, 50.0)),
            (0.9, 8.1, 9.0, (175.02994011976048, 58.98203592814371)),
            (0.833, 7.497, 9.0, (165.0, 65.0)),
            (0.5, 6.75, 9.0, (165.0, 65.0)),
            (1.2, 9.0, 10.799999999999999, (190.0, 50.0)),
        ] {
            assert_eq!(radio_aro(378, e), r378, "escala {e}");
            assert_eq!(radio_aro(504, e), r504, "escala {e}");
            assert_eq!(radio_aro(1080, e), 19.285714285714285, "escala {e}");
            assert_eq!(umbral_blanco(e), umbral, "escala {e}");
        }
    }

    /// Los `np.cos(np.radians(a))` y `np.sin(..)` con que el script muestrea
    /// el aro, apuntados en bits (numpy 2.5 en esta máquina, igual que
    /// `math.cos`).
    #[test]
    fn giro_como_numpy() {
        let cos: [u64; 30] = [
            0x3ff0000000000000, 0x3fef4cfc327a0080, 0x3fed3bc3aeff7f95, 0x3fe9e3779b97f4a8, 0x3fe5698496e20bd8, 0x3fe0000000000001,
            0x3fd3c6ef372fe950, 0x3fbac2609b3c576b, 0xbfbac2609b3c5772, 0xbfd3c6ef372fe94e, 0xbfdffffffffffffc, 0xbfe5698496e20bd8,
            0xbfe9e3779b97f4a7, 0xbfed3bc3aeff7f94, 0xbfef4cfc327a0080, 0xbff0000000000000, 0xbfef4cfc327a007f, 0xbfed3bc3aeff7f95,
            0xbfe9e3779b97f4a8, 0xbfe5698496e20bd7, 0xbfe0000000000004, 0xbfd3c6ef372fe952, 0xbfbac2609b3c5764, 0x3fbac2609b3c5749,
            0x3fd3c6ef372fe94c, 0x3fe0000000000001, 0x3fe5698496e20bd4, 0x3fe9e3779b97f4a7, 0x3fed3bc3aeff7f96, 0x3fef4cfc327a007f,
        ];
        let sin: [u64; 30] = [
            0x0000000000000000, 0x3fca9cd9ac4258f6, 0x3fda07f921061ad1, 0x3fe2cf2304755a5e, 0x3fe7c7d7a833bec2, 0x3febb67ae8584caa,
            0x3fee6f0e134454ff, 0x3fefd31f94f867c6, 0x3fefd31f94f867c6, 0x3fee6f0e13445500, 0x3febb67ae8584cab, 0x3fe7c7d7a833bec2,
            0x3fe2cf2304755a5f, 0x3fda07f921061ad5, 0x3fca9cd9ac4258f5, 0x3ca1a62633145c07, 0xbfca9cd9ac4258fc, 0xbfda07f921061ad1,
            0xbfe2cf2304755a5d, 0xbfe7c7d7a833bec3, 0xbfebb67ae8584ca9, 0xbfee6f0e134454ff, 0xbfefd31f94f867c7, 0xbfefd31f94f867c7,
            0xbfee6f0e13445500, 0xbfebb67ae8584caa, 0xbfe7c7d7a833bec5, 0xbfe2cf2304755a60, 0xbfda07f921061ad0, 0xbfca9cd9ac425909,
        ];
        for (k, &(c, s)) in giro().iter().enumerate() {
            assert_eq!((c.to_bits(), s.to_bits()), (cos[k], sin[k]), "{} grados", 12 * k);
        }
    }

    /// El acolchado de los recortes de 1440p (532×504) y 1080p (398×378).
    #[test]
    fn el_lienzo_respeta_la_proporcion() {
        assert_eq!(lienzo(532, 504), Lienzo { esc: 416.0 / 532.0, nw: 416, nh: 394, px: 0, py: 11 });
        assert_eq!(lienzo(398, 378), Lienzo { esc: 416.0 / 398.0, nw: 416, nh: 395, px: 0, py: 10 });
        assert_eq!(lienzo(300, 600), Lienzo { esc: 416.0 / 600.0, nw: 208, nh: 416, px: 104, py: 0 });
    }

    /// La entrada del modelo: RGB en planos, entre 255, con el gris 114 fuera
    /// del recorte.
    #[test]
    fn la_entrada_es_rgb_sobre_gris() {
        let (w, h) = (416, 208);
        let fr: Vec<u8> = (0..w * h).flat_map(|_| [10u8, 20, 30]).collect();
        let lz = lienzo(w, h);
        assert_eq!((lz.nw, lz.nh, lz.px, lz.py), (416, 208, 0, 104));
        let mut t = vec![0f32; 3 * IMGSZ * IMGSZ];
        preparar(&fr, w, h, &lz, &mut t);
        let plano = IMGSZ * IMGSZ;
        let en = |c: usize, y: usize, x: usize| t[c * plano + y * IMGSZ + x];
        assert_eq!([en(0, 0, 0), en(1, 0, 0), en(2, 0, 0)], [114.0 / 255.0; 3]);
        assert_eq!([en(0, 104, 5), en(1, 104, 5), en(2, 104, 5)], [30.0 / 255.0, 20.0 / 255.0, 10.0 / 255.0]);
        assert_eq!(en(2, 311, 415), 10.0 / 255.0);
        assert_eq!(en(2, 312, 415), 114.0 / 255.0);
    }

    /// Lo que da `nms` del script con las mismas cajas: fuera la repetida,
    /// las que solapan poco se quedan, por confianza y, en el empate, la
    /// primera.
    #[test]
    fn nms_como_el_script() {
        let cajas = [
            [100.0, 100.0, 20.0, 20.0, 0.9],
            [105.0, 100.0, 20.0, 20.0, 0.95],
            [300.0, 300.0, 10.0, 10.0, 0.5],
            [112.0, 100.0, 20.0, 20.0, 0.95],
            [100.0, 100.0, 20.0, 20.0, 0.9],
        ];
        assert_eq!(nms(&cajas), [(105.0, 100.0), (112.0, 100.0), (100.0, 100.0), (300.0, 300.0)]);
        assert_eq!(nms(&[]), []);
        // Solape justo por encima de 0,7: se quita; justo por debajo, no.
        assert_eq!(nms(&[[0.0, 0.0, 10.0, 10.0, 0.9], [1.0, 0.0, 10.0, 10.0, 0.8]]), [(0.0, 0.0)]);
        assert_eq!(nms(&[[0.0, 0.0, 10.0, 10.0, 0.9], [2.0, 0.0, 10.0, 10.0, 0.8]]), [(0.0, 0.0), (2.0, 0.0)]);
    }

    /// Un fotograma de `w × h` de fondo oscuro con un aro de color centrado
    /// en `(cx, cy)` entre los radios `r0` y `r1`.
    fn con_aro(w: usize, h: usize, (cx, cy): (f64, f64), (r0, r1): (f64, f64), bgr: [u8; 3]) -> Vec<u8> {
        let mut fr = vec![20u8; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let d = (x as f64 - cx).hypot(y as f64 - cy);
                if d >= r0 && d <= r1 {
                    fr[3 * (y * w + x)..3 * (y * w + x) + 3].copy_from_slice(&bgr);
                }
            }
        }
        fr
    }

    #[test]
    fn el_equipo_sale_del_aro() {
        let (w, h) = (100, 100);
        let azul = con_aro(w, h, (50.0, 50.0), (7.0, 13.0), [230, 120, 20]);
        let rojo = con_aro(w, h, (50.0, 50.0), (7.0, 13.0), [30, 30, 220]);
        // El aro azul es tu equipo, juegues en el lado que juegues.
        assert_eq!(equipo_de(&azul, w, h, (50.0, 50.0), 200, 9.0), Some(200));
        assert_eq!(equipo_de(&azul, w, h, (50.0, 50.0), 100, 9.0), Some(100));
        assert_eq!(equipo_de(&rojo, w, h, (50.0, 50.0), 100, 9.0), Some(200));
        // Sin aro (fondo apagado), o con el icono fuera del recorte: no se sabe.
        assert_eq!(equipo_de(&vec![20u8; w * h * 3], w, h, (50.0, 50.0), 100, 9.0), None);
        assert_eq!(equipo_de(&azul, w, h, (-40.0, -40.0), 100, 9.0), None);
    }

    /// Un marco blanco de 2 px es la cámara; una mancha blanca del mismo
    /// tamaño no, ni un trazo corto.
    #[test]
    fn la_camara_es_un_marco_blanco() {
        let (w, h) = (398usize, 378usize);
        let pinta = |fr: &mut Vec<u8>, (x0, y0, x1, y1): (usize, usize, usize, usize), lleno: bool| {
            for y in y0..y1 {
                for x in x0..x1 {
                    let borde = x < x0 + 2 || x >= x1 - 2 || y < y0 + 2 || y >= y1 - 2;
                    if lleno || borde {
                        fr[3 * (y * w + x)..3 * (y * w + x) + 3].copy_from_slice(&[235, 235, 235]);
                    }
                }
            }
        };
        let mut fr = vec![30u8; w * h * 3];
        pinta(&mut fr, (100, 120, 200, 190), false);
        pinta(&mut fr, (10, 10, 16, 14), true);
        // La dilatación de 3×3 lo agranda un píxel por cada lado.
        assert_eq!(camara_de(&fr, w, h, 1.0), Some((99, 119, 201, 191)));
        let mut mancha = vec![30u8; w * h * 3];
        pinta(&mut mancha, (100, 120, 200, 190), true);
        assert_eq!(camara_de(&mancha, w, h, 1.0), None);
        assert_eq!(camara_de(&vec![30u8; w * h * 3], w, h, 1.0), None);
    }

    /// El fichero como lo escribe `json.dump` del script (apuntado de Python
    /// con los mismos valores).
    #[test]
    fn json_como_el_script() {
        let cab = Cabecera { video_offset: 12.345, yo: 7, mi_equipo: 200, rect: RECT_FIJO };
        let muestras = vec![
            Sample { t: 0.0, icons: vec![], cam: None },
            Sample {
                t: 0.5,
                icons: vec![
                    Icon { x: redondear(123.456, 1), y: -0.0, team: Some(100) },
                    Icon { x: 1e-05, y: 14870.0, team: None },
                ],
                cam: Some([1.0, 2.0, 3.0, 4.0]),
            },
        ];
        assert_eq!(
            cab.json(&muestras),
            r#"{"fps": 2.0, "video_offset": 12.345, "self_participant_id": 7, "self_team_id": 200, "team_from": "ally_ring", "camera": 1, "rect": [0.787, 0.995, 0.622, 0.972], "samples": [{"t": 0.0, "icons": []}, {"t": 0.5, "icons": [{"x": 123.5, "y": -0.0, "team": 100}, {"x": 1e-05, "y": 14870.0, "team": null}], "cam": [1, 2, 3, 4]}]}"#
        );
        // Y lo escrito se vuelve a leer como posiciones.
        let p = Positions::from_json(&cab.json(&muestras)).unwrap();
        assert_eq!((p.samples.len(), p.samples[1].icons[0].team, p.samples[1].cam), (2, Some(100), Some([1.0, 2.0, 3.0, 4.0])));
    }

    /// Se reanuda sólo un parcial del mismo vídeo y con los mismos
    /// parámetros; uno sin `rect` vale si el recorte es el fijo.
    #[test]
    fn se_reanuda_solo_el_mismo_analisis() {
        let dir = std::env::temp_dir().join(format!("lr_mm_reanudar_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let parcial = dir.join("minimap_positions.json.part");
        let cab = Cabecera { video_offset: 3.0, yo: 2, mi_equipo: 100, rect: RECT_FIJO };
        let muestras = vec![Sample { t: 7.5, icons: vec![Icon { x: 1.5, y: 2.5, team: None }], cam: None }];
        std::fs::write(&parcial, cab.json(&muestras)).unwrap();
        let r = reanudar(&parcial, &cab);
        assert_eq!((r.len(), r[0].t, r[0].icons[0].x), (1, 7.5, 1.5));
        // `3` y `3.0` son lo mismo para Python; sin `rect`, el fijo.
        std::fs::write(&parcial, r#"{"fps": 2, "video_offset": 3, "self_participant_id": 2, "self_team_id": 100, "team_from": "ally_ring", "camera": 1, "samples": [{"t": 1.0, "icons": []}]}"#).unwrap();
        assert_eq!(reanudar(&parcial, &cab).len(), 1);
        let otro = Cabecera { rect: (0.7, 0.9, 0.6, 0.9), ..cab };
        assert_eq!(reanudar(&parcial, &otro).len(), 0);
        for (k, v) in [("video_offset", "4.0"), ("self_participant_id", "3"), ("team_from", "null"), ("camera", "0")] {
            let raw = cab.json(&muestras).replacen(&format!("\"{k}\": "), &format!("\"{k}\": {v}, \"_\": "), 1);
            std::fs::write(&parcial, raw).unwrap();
            assert_eq!(reanudar(&parcial, &cab).len(), 0, "{k}");
        }
        std::fs::write(&parcial, "{roto").unwrap();
        assert_eq!(reanudar(&parcial, &cab).len(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(reanudar(&parcial, &cab).len(), 0);
    }

    /// Lee un vídeo con el detector de Rust, para compararlo con el script:
    /// `LR_MM_VIDEO`, `LR_MM_SALIDA`, `LR_MM_WH` ("2560x1440"), `LR_FFMPEG`,
    /// `LR_ONNX_DLL`, `LR_MM_MODELO` y, si se quieren, `LR_MM_RECT`
    /// ("x0,x1,y0,y1"), `LR_MM_OFFSET`, `LR_MM_YO`, `LR_MM_EQUIPO` y
    /// `LR_MM_DURACION`.
    #[test]
    fn minimapa_de_un_video() {
        let var = |k: &str| std::env::var(k).ok();
        let (Some(video), Some(salida), Some(wh), Some(ffmpeg), Some(dll), Some(modelo)) =
            (var("LR_MM_VIDEO"), var("LR_MM_SALIDA"), var("LR_MM_WH"), var("LR_FFMPEG"), var("LR_ONNX_DLL"), var("LR_MM_MODELO"))
        else {
            return;
        };
        let inicio = std::time::Instant::now();
        crate::onnx::iniciar(Path::new(&dll)).unwrap();
        let mut m = crate::onnx::cargar(Path::new(&modelo)).unwrap();
        let (w, h) = wh.split_once('x').unwrap();
        let rect = var("LR_MM_RECT").map_or(RECT_FIJO, |r| {
            let v: Vec<f64> = r.split(',').map(|s| s.parse().unwrap()).collect();
            (v[0], v[1], v[2], v[3])
        });
        let lectura = Lectura {
            ffmpeg: &ffmpeg,
            video: &video,
            salida: Path::new(&salida),
            ancho: w.parse().unwrap(),
            alto: h.parse().unwrap(),
            duracion: var("LR_MM_DURACION").and_then(|d| d.parse().ok()),
            rect,
            video_offset: var("LR_MM_OFFSET").map_or(0.0, |v| v.parse().unwrap()),
            yo: var("LR_MM_YO").map_or(1, |v| v.parse().unwrap()),
            mi_equipo: var("LR_MM_EQUIPO").map_or(100, |v| v.parse().unwrap()),
        };
        let mut avances = Vec::new();
        // Con `LR_MM_CON_HUD`, las dos lecturas en la misma pasada, como la app
        // (y las variables de `hud_de_un_video`).
        let (mut lector, mut hud) = (None, None);
        if var("LR_MM_CON_HUD").is_some() {
            let d = crate::frames::Descodificacion::de(&ffmpeg, &video);
            let (filtro, ancho, alto, cola) = crate::hud::tests::salida_de_prueba(d);
            let (del_minimapa, del_hud) =
                lectura.lanzar_con(d, &crate::frames::Salida { filtro: &filtro, ancho, alto, cola }).unwrap();
            lector = Some(del_minimapa);
            hud = Some(std::thread::spawn(move || crate::hud::tests::leer_de_prueba(Some(del_hud))));
        }
        let r = leer_video(&lectura, &mut m, lector, &|| false, &mut |_| {}, &mut |p| avances.push(p));
        if let Some(h) = hud {
            assert!(h.join().unwrap());
        }
        println!("{r:?} en {:.2} s; avance {avances:?}", inicio.elapsed().as_secs_f64());
        assert!(r.is_ok());
    }

    /// Parar a media lectura corta enseguida sin escribir nada; matar a
    /// ffmpeg (lo que hace `cancelar`) sin la marca es un vídeo leído a
    /// medias: no hay fichero final y lo hecho queda en el parcial. Pide
    /// `LR_MM_VIDEO`, `LR_MM_WH`, `LR_FFMPEG`, `LR_ONNX_DLL` y `LR_MM_MODELO`.
    #[test]
    fn parar_corta_la_lectura() {
        let var = |k: &str| std::env::var(k).ok();
        let (Some(video), Some(wh), Some(ffmpeg), Some(dll), Some(modelo)) =
            (var("LR_MM_VIDEO"), var("LR_MM_WH"), var("LR_FFMPEG"), var("LR_ONNX_DLL"), var("LR_MM_MODELO"))
        else {
            return;
        };
        crate::onnx::iniciar(Path::new(&dll)).unwrap();
        let mut m = crate::onnx::cargar(Path::new(&modelo)).unwrap();
        let dir = std::env::temp_dir().join(format!("lr_mm_parar_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let salida = dir.join("minimap_positions.json");
        let parcial = dir.join("minimap_positions.json.part");
        let (w, h) = wh.split_once('x').unwrap();
        let lectura = Lectura {
            ffmpeg: &ffmpeg,
            video: &video,
            salida: &salida,
            ancho: w.parse().unwrap(),
            alto: h.parse().unwrap(),
            duracion: None,
            rect: RECT_FIJO,
            video_offset: 0.0,
            yo: 1,
            mi_equipo: 100,
        };
        let (pid, leidos) = (std::cell::Cell::new(0u32), std::cell::Cell::new(0usize));
        let r = leer_video(
            &lectura,
            &mut m,
            None,
            &|| {
                leidos.set(leidos.get() + 1);
                leidos.get() > 3
            },
            &mut |p| pid.set(p),
            &mut |_| {},
        );
        assert!(matches!(r, Err(FalloLectura::Parada)), "{r:?}");
        assert!(pid.get() != 0 && !salida.exists() && !parcial.exists());

        let inicio = std::time::Instant::now();
        let r = leer_video(
            &lectura,
            &mut m,
            None,
            &|| false,
            &mut |p| {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    let mut cmd = std::process::Command::new("taskkill");
                    let _ = crate::proc::hide_console(cmd.args(["/F", "/T", "/PID", &p.to_string()])).output();
                });
            },
            &mut |_| {},
        );
        println!("ffmpeg muerto: {r:?} en {:.2} s", inicio.elapsed().as_secs_f64());
        assert!(matches!(r, Err(FalloLectura::Leer(_))), "{r:?}");
        assert!(!salida.exists() && parcial.exists());
        // La pasada siguiente lo retoma donde se quedó.
        assert!(!reanudar(&parcial, &Cabecera { video_offset: 0.0, yo: 1, mi_equipo: 100, rect: RECT_FIJO }).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn recorte_por_entorno() {
        assert!(rect_valido(RECT_FIJO));
        assert!(!rect_valido((0.9, 0.8, 0.6, 0.9)));
        assert!(!rect_valido((0.7, 0.8, 0.6, 0.6)));
        assert!(!rect_valido((f64::NAN, 0.8, 0.6, 0.9)));
        assert!(!rect_valido((0.5, 1.2, 0.6, 0.9)));
    }

    #[test]
    fn lado_rojo_viejo_se_invierte() {
        // Aro azul (= tu equipo) venía como 100 aunque jugaras en el 200.
        let p = Positions::from_json(&fichero(200, "")).unwrap();
        assert_eq!(equipos(&p), vec![Some(200), Some(100), None]);
    }

    #[test]
    fn lado_azul_viejo_no_cambia() {
        let p = Positions::from_json(&fichero(100, "")).unwrap();
        assert_eq!(equipos(&p), vec![Some(100), Some(200), None]);
    }

    #[test]
    fn fichero_nuevo_no_se_toca() {
        let p = Positions::from_json(&fichero(200, r#","team_from":"ally_ring""#)).unwrap();
        assert_eq!(equipos(&p), vec![Some(100), Some(200), None]);
    }

    fn con_rect(r: Rect) -> String {
        format!(r#"{{"fps": 2.0, "camera": 1, "rect": [{}, {}, {}, {}], "samples": [{{"t": 0.0"#, r.0, r.1, r.2, r.3)
    }

    /// Las cabeceras de los dos scripts: la de `minimap_positions.py`
    /// (`json.dump` con espacios) y la de `oleadas.py` (compacta).
    #[test]
    fn el_recorte_se_lee_de_la_cabecera() {
        let uno = crate::camera_input::minimapa_rect(2560.0, 1440.0, 1.0, false);
        assert_eq!(rect_medido(&con_rect(uno)), Some(uno));
        let oleadas = r#"{"v":1,"width":2560,"height":1440,"rect":[0.787,0.995,0.622,0.972],"frames":[{"a":[[1,2]]"#;
        assert_eq!(rect_medido(oleadas), Some(RECT_FIJO));
        // Sin `rect`: de antes del 2026-10-19, medido con el fijo.
        assert_eq!(rect_medido(r#"{"fps": 2.0, "camera": 1, "samples": [{"t": 0.0, "icons": []"#), Some(RECT_FIJO));
        // Roto: no se sabe de dónde salen las coordenadas.
        assert_eq!(rect_medido(r#"{"rect": [0.7, 0.9], "samples": []"#), None);
        assert_eq!(rect_medido(r#"{"rect": [0.9, 0.8, 0.6, 0.9], "samples": []"#), None);
        // Sólo cuenta la cabecera, no lo que haya en las muestras.
        assert_eq!(rect_medido(r#"{"samples": [{"rect": [0.1, 0.2, 0.3, 0.4]"#), Some(RECT_FIJO));
    }

    /// Lo que decide si se vuelve a medir: a escala 3 nada (el recorte nuevo
    /// es el fijo salvo el último bit); a otra escala, o volteado, sí.
    #[test]
    fn solo_se_vuelve_a_medir_con_otro_recorte() {
        use crate::camera_input::{minimapa_rect, rect_heredado};
        let viejo = r#"{"fps": 2.0, "camera": 1, "samples": []"#;
        assert!(mismo_recorte(viejo, minimapa_rect(2560.0, 1440.0, 3.0, false)));
        assert!(mismo_recorte(viejo, rect_heredado(1.0)));
        assert!(!mismo_recorte(viejo, minimapa_rect(2560.0, 1440.0, 1.0, false)));
        assert!(!mismo_recorte(viejo, minimapa_rect(2560.0, 1440.0, 2.0, false)));
        assert!(!mismo_recorte(viejo, minimapa_rect(2560.0, 1440.0, 3.0, true)));
        // Ya medido con el suyo: al día.
        let r = minimapa_rect(1920.0, 1080.0, 1.0, true);
        assert!(mismo_recorte(&con_rect(r), r));
        // Con un recorte que no vale el script usó el fijo: no hay que repetir.
        assert!(mismo_recorte(viejo, (0.9, 0.8, 0.6, 0.9)));
        assert!(!mismo_recorte(r#"{"rect": [1, 2], "samples": []"#, RECT_FIJO));
    }

    /// Sobre la biblioteca de verdad de esta máquina. Se activa con `LR_REAL=1`
    /// y sólo lee.
    ///
    /// - Las partidas a escala 3 (todas las de hoy) no se vuelven a medir: ni
    ///   el minimapa, ni las oleadas, ni el HUD.
    /// - Las de otro cliente (ajustes leídos con otra escala, o el minimapa
    ///   volteado) son lo primero que hay que mirar cuando exista una: los
    ///   clics dentro de su recorte frente a los de la franja de 120 px junto
    ///   a su borde interior (aquí, 365 frente a 0), el equipo y la cámara por
    ///   muestra (aquí, 97-100 % y 89-98 % en las 26), el rastro propio contra
    ///   tus muertes y si el HUD se pudo leer. Aún no hay ninguna.
    ///
    /// `LR_REAL=1 cargo test --lib minimap::tests::geometria_en_partidas_reales -- --nocapture`
    #[test]
    fn geometria_en_partidas_reales() {
        if std::env::var("LR_REAL").is_err() {
            return;
        }
        let cal = crate::camera_input::Calibracion::actual();
        let (mut de_siempre, mut de_otro) = (0, 0);
        for ligera in crate::storage::load_all_matches() {
            if ligera.is_vod {
                continue;
            }
            let id = ligera.id.clone();
            let rect = cal.rect(&ligera);
            let escala = ligera.hud_settings.as_ref().map(|h| (h.minimap_scale, h.flip_minimap, h.global_scale));
            let pos = cabecera(&ruta(&id));
            let ole = cabecera(&crate::oleadas::ruta(&id));
            let hud = std::fs::read_to_string(crate::hud::ruta(&id)).ok();
            if pos.is_none() && ole.is_none() && hud.is_none() {
                continue;
            }

            if crate::camera_input::mismo_rect(rect, RECT_FIJO) {
                // Lo de siempre: con el mismo recorte, nada se repite.
                for (que, cab) in [("el minimapa", &pos), ("las oleadas", &ole)] {
                    if let Some(c) = cab {
                        assert!(mismo_recorte(c, rect), "{id}: {que} se volvería a medir");
                    }
                }
                if pos.is_some() {
                    assert!(es_actual(&id), "{id}: el lote la volvería a medir");
                }
                if hud.is_some() {
                    assert!(crate::hud::al_dia(&id), "{id}: el HUD se volvería a leer");
                }
                de_siempre += 1;
                continue;
            }

            de_otro += 1;
            println!("{id}: ajustes {escala:?}, recorte {rect:?}");
            if let Some(m) = crate::storage::load_match_by_id(&id) {
                let (w, h) = (m.mouse_space_w as f64, m.mouse_space_h as f64);
                let (x0, x1, y0, y1) = (rect.0 * w, rect.1 * w, rect.2 * h, rect.3 * h);
                let volteado = escala.is_some_and(|e| e.1);
                let izq: Vec<_> = m.mouse_events.iter().filter(|e| e.evt == "left_click" && e.y >= y0 && e.y <= y1).collect();
                let dentro = izq.iter().filter(|e| e.x >= x0 && e.x <= x1).count();
                // El borde que da al campo de batalla: el izquierdo, o el
                // derecho con el minimapa volteado.
                let franja = izq
                    .iter()
                    .filter(|e| if volteado { e.x > x1 && e.x <= x1 + 120.0 } else { e.x >= x0 - 120.0 && e.x < x0 })
                    .count();
                println!("   clics: {dentro} dentro, {franja} en la franja");
                assert!(franja * 100 <= dentro.max(100), "{id}: el recorte no cae donde se hace clic");
            }
            if let (Some(c), Ok(raw)) = (&pos, std::fs::read_to_string(ruta(&id))) {
                let Some(p) = Positions::from_json(&raw) else { continue };
                if !mismo_recorte(c, rect) {
                    println!("   minimapa medido con otro recorte {:?}: hay que volver a medirlo", rect_medido(c));
                } else {
                    let iconos: Vec<&Icon> = p.samples.iter().flat_map(|s| s.icons.iter()).collect();
                    let con_equipo = iconos.iter().filter(|i| i.team.is_some()).count() as f64 / iconos.len().max(1) as f64;
                    let con_camara = p.samples.iter().filter(|s| s.cam.is_some()).count() as f64 / p.samples.len().max(1) as f64;
                    println!("   minimapa: {} muestras, equipo {:.1} %, cámara {:.1} %", p.samples.len(), 100.0 * con_equipo, 100.0 * con_camara);
                    assert!(con_equipo >= 0.95, "{id}: el aro no se lee");
                    assert!(con_camara >= 0.85, "{id}: el recuadro de la cámara no se encuentra");
                    let tl = crate::storage::load_raw_timeline(&id)
                        .and_then(|r| serde_json::from_str::<crate::riot_api::TimelineDto>(&r).ok());
                    if let Some(tl) = tl {
                        let rastro = p.follow(&anclas_de(&tl, p.self_participant_id));
                        let mut errores: Vec<f64> = tl
                            .info
                            .frames
                            .iter()
                            .flat_map(|f| f.events.iter())
                            .filter(|e| e.event_type == "CHAMPION_KILL" && e.victimId == p.self_participant_id)
                            .filter_map(|e| {
                                let pos = e.position.as_ref()?;
                                let t = e.timestamp as f64 / 1000.0 - 1.0;
                                let f = rastro.iter().filter(|f| f.sec <= t + 0.6 && f.sec >= t - 2.0).last()?;
                                Some((f.x - pos.x as f64).hypot(f.y - pos.y as f64))
                            })
                            .collect();
                        errores.sort_by(|a, b| a.total_cmp(b));
                        if let Some(mediana) = errores.get(errores.len() / 2) {
                            println!("   rastro propio en tus {} muertes: mediana {mediana:.0} u", errores.len());
                            assert!(*mediana < 1000.0, "{id}: el rastro no te sigue");
                        }
                    }
                }
            }
            if let Some(raw) = &hud {
                let ok = serde_json::from_str::<serde_json::Value>(raw).ok().and_then(|v| v.get("hud_ok")?.as_f64());
                println!("   HUD: al día {}, barra en el {:.0} %", crate::hud::al_dia(&id), 100.0 * ok.unwrap_or(0.0));
                if crate::hud::al_dia(&id) {
                    assert!(ok.unwrap_or(0.0) >= crate::hud::LEGIBLE, "{id}: el HUD no se encuentra con su GlobalScale");
                }
            }
        }
        println!("{de_siempre} partidas con el minimapa de siempre, al día; {de_otro} de otro cliente");
    }

    /// ¿Sigue el rastro a la persona correcta? La verdad son los minutos
    /// exactos de la API: se esconden los impares, se sigue con los pares y se
    /// mira dónde quedó el rastro en los escondidos. Compara la pasada sólo
    /// hacia delante (lo de antes) con `follow` en los dos sentidos.
    /// `MIS_PARTIDAS_DIR=... cargo test --lib seguimiento_en_mis_partidas -- --nocapture`
    #[test]
    fn seguimiento_en_mis_partidas() {
        let Ok(dir) = std::env::var("MIS_PARTIDAS_DIR") else { return };
        let mut err_ida = Vec::new();
        let mut err_dos = Vec::new();
        let (mut falta_ida, mut falta_dos, mut total) = (0, 0, 0);
        for d in std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()) {
            let (Ok(rtl), Ok(rp)) = (
                std::fs::read_to_string(d.join("riot_timeline.json")),
                std::fs::read_to_string(d.join("minimap_positions.json")),
            ) else { continue };
            let Ok(tl) = serde_json::from_str::<crate::riot_api::TimelineDto>(&rtl) else { continue };
            let Some(pos) = Positions::from_json(&rp) else { continue };
            // Para comparar con/sin cámara sobre las mismas partidas.
            if std::env::var("TRK_SOLO_CAM").is_ok() && pos.samples.iter().all(|s| s.cam.is_none()) { continue }
            let k = pos.self_participant_id.to_string();
            let anclas: Vec<(f64, f64, f64)> = tl.info.frames.iter().filter_map(|f| {
                let p = f.participantFrames.get(&k)?.position.as_ref()?;
                Some((f.timestamp as f64 / 1000.0, p.x as f64, p.y as f64))
            }).collect();
            let usadas: Vec<_> = anclas.iter().enumerate().filter(|(i, _)| i % 2 == 0).map(|(_, a)| *a).collect();
            let escondidas: Vec<_> = anclas.iter().enumerate().filter(|(i, _)| i % 2 == 1).map(|(_, a)| *a).collect();
            let ida = pos.follow_pass(&usadas, false);
            let dos = pos.follow(&usadas);
            for (t, x, y) in escondidas {
                total += 1;
                let en = |r: &Vec<Fix>| r.iter().find(|f| (f.sec - t).abs() <= 0.5).map(|f| (f.x - x).hypot(f.y - y));
                match en(&ida) { Some(e) => err_ida.push(e), None => falta_ida += 1 }
                match en(&dos) { Some(e) => err_dos.push(e), None => falta_dos += 1 }
                if let Some(e) = en(&dos) {
                    if e > 1500.0 {
                        // ¿Estaba tu icono en esa muestra?
                        let m = pos.samples.iter().min_by(|p, q| ((p.t - pos.video_offset) - t).abs().total_cmp(&((q.t - pos.video_offset) - t).abs()));
                        let visto = m.is_some_and(|m| m.icons.iter().any(|i| i.team == Some(pos.self_team_id) && (i.x - x).hypot(i.y - y) < 300.0));
                        let muerto = tl.info.frames.iter().flat_map(|f| f.events.iter()).any(|e| e.event_type == "CHAMPION_KILL" && e.victimId == pos.self_participant_id && t - (e.timestamp as f64 / 1000.0) >= 0.0 && t - (e.timestamp as f64 / 1000.0) < 60.0);
                        if std::env::var("TRK_DEBUG").is_ok() {
                            println!("FALLO {} t={:.0} err={:.0} tu_icono_visible={} muerto_reciente={} verdad=({:.0},{:.0})", d.file_name().unwrap().to_string_lossy(), t, e, visto, muerto, x, y);
                        }
                    }
                }
            }
        }
        let resumen = |v: &mut Vec<f64>, falta: usize| {
            v.sort_by(|a, b| a.total_cmp(b));
            let mal = v.iter().filter(|e| **e > 1500.0).count();
            format!("con rastro {}/{} · mediana {:.0} u · p90 {:.0} u · en otro icono (>1500 u) {} ({:.1}%)",
                v.len(), v.len() + falta, v[v.len() / 2], v[v.len() * 9 / 10], mal, 100.0 * mal as f64 / v.len() as f64)
        };
        println!("{total} minutos escondidos");
        println!("solo hacia delante: {}", resumen(&mut err_ida, falta_ida));
        println!("camino entre anclajes: {}", resumen(&mut err_dos, falta_dos));
    }

    #[test]
    fn traza_un_tramo() {
        let Ok(dir) = std::env::var("TRK_TRAZA") else { return };
        let d = std::path::Path::new(&dir);
        let tl: crate::riot_api::TimelineDto = serde_json::from_str(&std::fs::read_to_string(d.join("riot_timeline.json")).unwrap()).unwrap();
        let pos = Positions::from_json(&std::fs::read_to_string(d.join("minimap_positions.json")).unwrap()).unwrap();
        let k = pos.self_participant_id.to_string();
        let anclas: Vec<(f64, f64, f64)> = tl.info.frames.iter().enumerate().filter(|(i, _)| i % 2 == 0).filter_map(|(_, f)| {
            let p = f.participantFrames.get(&k)?.position.as_ref()?;
            Some((f.timestamp as f64 / 1000.0, p.x as f64, p.y as f64))
        }).collect();
        println!("anclas {:?}", &anclas[..2]);
        let tramo = pos.camino(anclas[0], anclas[1], &pos.centros_de_camara());
        match tramo {
            None => println!("SIN CAMINO"),
            Some(t) => for f in t.iter().filter(|f| (f.sec * 2.0).round() as i64 % 10 == 0) { println!("{:.1} ({:.0},{:.0})", f.sec, f.x, f.y) },
        }
    }

    /// Exactitud con TODOS los anclajes, como en producción. La verdad son tus
    /// muertes: la API da la posición exacta al milisegundo, a mitad de minuto.
    #[test]
    fn seguimiento_en_tus_muertes() {
        let Ok(dir) = std::env::var("MIS_PARTIDAS_DIR") else { return };
        let (mut ida, mut camino, mut n) = (Vec::new(), Vec::new(), 0);
        for d in std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()) {
            let (Ok(rtl), Ok(rp)) = (
                std::fs::read_to_string(d.join("riot_timeline.json")),
                std::fs::read_to_string(d.join("minimap_positions.json")),
            ) else { continue };
            let Ok(tl) = serde_json::from_str::<crate::riot_api::TimelineDto>(&rtl) else { continue };
            let Some(pos) = Positions::from_json(&rp) else { continue };
            // Para comparar con/sin cámara sobre las mismas partidas.
            if std::env::var("TRK_SOLO_CAM").is_ok() && pos.samples.iter().all(|s| s.cam.is_none()) { continue }
            let anclas = anclas_de(&tl, pos.self_participant_id);
            let a = pos.follow_pass(&anclas, false);
            let b = pos.follow(&anclas);
            for e in tl.info.frames.iter().flat_map(|f| f.events.iter()) {
                if e.event_type != "CHAMPION_KILL" || e.victimId != pos.self_participant_id { continue }
                let Some(p) = e.position.as_ref() else { continue };
                // Justo ANTES de morir: después tu icono ya no está.
                let t = e.timestamp as f64 / 1000.0 - 1.0;
                n += 1;
                let err = |r: &Vec<Fix>| r.iter().filter(|f| f.sec <= t + 0.6 && f.sec >= t - 2.0).last().map(|f| (f.x - p.x as f64).hypot(f.y - p.y as f64));
                if let Some(x) = err(&a) { ida.push(x) }
                if let Some(x) = err(&b) { camino.push(x) }
            }
        }
        let r = |v: &mut Vec<f64>| { v.sort_by(|a, b| a.total_cmp(b)); let mal = v.iter().filter(|e| **e > 1500.0).count();
            format!("con rastro {}/{} · mediana {:.0} u · en otro icono {} ({:.0}%)", v.len(), n, v[v.len() / 2], mal, 100.0 * mal as f64 / v.len() as f64) };
        println!("{n} muertes");
        println!("antes (solo hacia delante): {}", r(&mut ida));
        println!("camino entre anclajes:      {}", r(&mut camino));
    }
}
