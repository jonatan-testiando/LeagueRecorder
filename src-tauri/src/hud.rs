//! Lectura del HUD de una partida grabada: tu vida y los efectos que te ponen.
//!
//! La hace [`leer_video`] sobre el vídeo y deja `hud_vida.json` en la carpeta
//! de la partida. Es el port a Rust de `python_scripts/hud_vida.py` (ver su
//! docstring para qué mide y con qué error), que se queda en el repositorio
//! sólo para comprobar que los dos dan lo mismo. Lo usa [`crate::golpes`] para
//! sacar cada golpe que te comes.
//!
//! Va en el mismo lote que el minimapa ([`crate::minimap::lanzar_lote`]): son
//! dos pasadas sobre el mismo vídeo y las dos esperan a lo mismo (vídeo y datos
//! de Riot). Una partida de 27 min en AV1 1440p tarda ~2 min; en H.264 1080p,
//! ~1-2 min.
//!
//! Los iconos de los rivales salen de CommunityDragon (`hud/icons2d`, los que
//! usa el propio juego para la fila de efectos) y se guardan junto a la caché
//! de Data Dragon. Sin red se lee igual la vida; sólo se pierde el "quién".

use std::path::{Path, PathBuf};

pub const FICHERO: &str = "hud_vida.json";

const CDRAGON: &str = "https://raw.communitydragon.org/latest/game/assets/characters";

pub fn ruta(match_id: &str) -> PathBuf {
    crate::storage::get_match_dir(match_id).join(FICHERO)
}

/// Por debajo de esta fracción de fotogramas con barra verde, el HUD no estaba
/// donde se le buscó (otra escala de HUD en el juego): la vida no se puede
/// leer y un 0 no quiere decir nada. Muerto también da 0, pero nadie pasa más
/// de media partida muerto. Ver la cabecera de `hud_vida.py`.
pub const LEGIBLE: f64 = 0.5;

/// Cuánto más grande que en la máquina de desarrollo es el HUD de abajo (la
/// barra de vida y la fila de efectos) con `HUD.GlobalScale` = `global_scale`.
///
/// `hud_vida.py` se midió con GlobalScale = 0, el mínimo del deslizador, que
/// es el de esta máquina: con cualquier otro la barra no está donde se la
/// busca y el HUD sale ilegible. El modelo es el de iTero Coach para su
/// overlay de la barra de habilidades (`docs/analisis-itero-coach-2026-10.md`
/// §4): cada medida es `base + pendiente·GlobalScale`, con la pendiente la
/// mitad de la base, anclado abajo en el centro. GlobalScale va de 0 a 1;
/// fuera de ahí sólo sale de editar el fichero a mano y se acota.
///
/// Medido agrandando ×1,5 el HUD de dos clips reales (1080p y 1440p) desde
/// ese ancla: leído a escala 1, la barra sale en el 0-1 % de las lecturas;
/// con 1,5, en el 100 % y con la misma vida que el clip original (±20
/// milésimas en el 99 %). Que el juego lo agrande así NO está comprobado con
/// una grabación: no hay ninguna con otro GlobalScale.
pub fn escala_hud(global_scale: f64) -> f64 {
    let g = if global_scale.is_finite() { global_scale.clamp(0.0, 1.0) } else { 0.0 };
    1.0 + g / 2.0
}

/// La escala del HUD de una partida. Sin ajustes guardados (partidas de antes
/// de leerlos), la de siempre.
pub fn escala_de(meta: &crate::storage::MatchMetadata) -> f64 {
    meta.hud_settings.as_ref().and_then(|h| h.global_scale).map(escala_hud).unwrap_or(1.0)
}

/// La escala con la que se leyó un `hud_vida.json`, de su cabecera. Sin
/// `hud_scale` es de antes de esto, leído a escala 1.
fn escala_leida(cabecera: &str) -> Option<f64> {
    let Some(i) = cabecera.find("\"hud_scale\":") else { return Some(1.0) };
    let resto = &cabecera[i + "\"hud_scale\":".len()..];
    let fin = resto.find([',', '}']).unwrap_or(resto.len());
    resto[..fin].trim().parse().ok()
}

/// ¿Está leído, y con la escala de HUD y los rivales de la partida? Uno leído
/// con otra escala miró la barra en otro sitio: lo normal es que saliera ilegible.
pub fn al_dia(match_id: &str) -> bool {
    let Some(cab) = crate::minimap::cabecera(&ruta(match_id)) else { return false };
    let Some(meta) = crate::storage::metadata_ligera(match_id) else { return true };
    escala_leida(&cab).is_some_and(|e| (e - escala_de(&meta)).abs() < 1e-9) && !sin_rivales(&cab, &meta)
}

/// ¿Se leyó sin saber quiénes eran los rivales? Hasta la versión 1 se buscaban
/// comparando tu campeón por el nombre visible: con «Maestro Yi» o «K'Sante» no
/// salía ninguno, y la lectura no pudo nombrar ningún efecto. Una lista vacía
/// con el nombre bien es otra cosa (no se pudieron bajar los iconos).
fn sin_rivales(cabecera: &str, meta: &crate::storage::MatchMetadata) -> bool {
    cabecera.contains("\"v\":1,")
        && cabecera.contains("\"rivals\":[]")
        && meta.participants.iter().any(|p| p.is_self && p.champion != meta.champion)
}

#[derive(serde::Deserialize)]
struct Vida {
    fps: f64,
    hud_ok: f64,
    hp: Vec<i32>,
}

/// La serie de vida de un `hud_vida.json`: `(fps, hp)`, con `hp[i]` en
/// milésimas de la barra en el segundo de VÍDEO `i / fps`. `None` si el
/// fichero no se entiende o el HUD no es legible (`LEGIBLE`).
pub fn vida(raw: &str) -> Option<(f64, Vec<i32>)> {
    let v: Vida = serde_json::from_str(raw).ok()?;
    (v.hud_ok >= LEGIBLE && v.fps > 0.0).then_some((v.fps, v.hp))
}

/// Una lectura en marcha.
#[derive(Default)]
struct EnCurso {
    /// PID de su ffmpeg: 0 hasta que se lanza, y siempre si es del minimapa.
    pid: u32,
    /// Se ha pedido parar.
    parada: bool,
    /// Sale del ffmpeg del minimapa (`crate::minimap`): para con él.
    compartida: bool,
}

/// Lecturas en marcha, por partida.
fn en_curso() -> &'static std::sync::Mutex<std::collections::HashMap<String, EnCurso>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, EnCurso>>> =
        std::sync::OnceLock::new();
    M.get_or_init(Default::default)
}

pub fn leyendo(match_id: &str) -> bool {
    en_curso().lock().map(|m| m.contains_key(match_id)).unwrap_or(false)
}

/// ¿Se puede leer el HUD de esta partida y aún no se ha hecho?
pub fn falta(_app: &tauri::AppHandle, match_id: &str) -> bool {
    if al_dia(match_id) {
        return false;
    }
    let Ok(meta) = crate::storage::get_match_metadata(match_id) else { return false };
    !meta.is_vod
        && meta.video_offset.is_some()
        && Path::new(&meta.video_path).exists()
        && crate::storage::get_raw_match_path(match_id).exists()
        && crate::storage::get_timeline_path(match_id).exists()
}

/// Partidas propias y sincronizadas sin el HUD leído, de la más nueva a la más vieja.
pub fn pendientes(app: &tauri::AppHandle) -> Vec<String> {
    let mut ms: Vec<crate::storage::MatchMetadata> = crate::storage::load_all_matches()
        .into_iter()
        .filter(|m| !m.is_vod && m.riot_match_id.is_some())
        .collect();
    ms.sort_by(|a, b| b.date.cmp(&a.date));
    ms.into_iter().filter(|m| falta(app, &m.id)).map(|m| m.id).collect()
}

/// Los rivales de la partida, en minúsculas (el nombre de carpeta de CommunityDragon).
fn rivales(match_id: &str) -> Vec<String> {
    let Ok(meta) = crate::storage::get_match_metadata(match_id) else { return Vec::new() };
    let Some(raw) = crate::storage::load_raw_match(match_id) else { return Vec::new() };
    let Ok(m) = serde_json::from_str::<crate::riot_api::MatchDto>(&raw) else { return Vec::new() };
    let Some(yo) = crate::jugador::indice(&meta, &m.info.participants).map(|i| &m.info.participants[i]) else {
        return Vec::new();
    };
    m.info
        .participants
        .iter()
        .filter(|p| p.teamId != yo.teamId)
        .map(|p| p.championName.to_lowercase())
        .collect()
}

pub fn dir_iconos() -> PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| "C:".to_string());
    Path::new(&appdata).join("LeagueRecorder").join("cdragon_icons2d")
}

/// Baja (una vez) los iconos de efecto de un campeón. Devuelve si hay alguno.
///
/// El listado de la carpeta es el HTML que sirve CommunityDragon: se sacan los
/// `href="*.png"`. Un campeón sin iconos o sin red no es un error: la lectura
/// de la vida sigue y ese campeón no se podrá nombrar.
async fn bajar_iconos(champ: &str) -> bool {
    // Sólo letras: es una ruta en disco y un trozo de URL.
    if champ.is_empty() || !champ.chars().all(|c| c.is_ascii_alphanumeric()) {
        return false;
    }
    let dir = dir_iconos().join(champ);
    if std::fs::read_dir(&dir).map(|mut d| d.next().is_some()).unwrap_or(false) {
        return true;
    }
    let Ok(cliente) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
    else {
        return false;
    };
    let base = format!("{CDRAGON}/{champ}/hud/icons2d/");
    let Ok(listado) = async { cliente.get(&base).send().await?.text().await }.await else {
        return false;
    };
    let nombres: Vec<String> = listado
        .split("href=\"")
        .skip(1)
        .filter_map(|s| s.split('"').next())
        .filter(|n| {
            n.ends_with(".png")
                && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
        })
        .map(str::to_string)
        .take(60)
        .collect();
    if nombres.is_empty() {
        return false;
    }
    // A una carpeta aparte y luego se renombra: una descarga cortada no deja
    // media carpeta que la próxima vez parezca completa.
    let tmp = dir_iconos().join(format!("{champ}.tmp"));
    let _ = std::fs::remove_dir_all(&tmp);
    if std::fs::create_dir_all(&tmp).is_err() {
        return false;
    }
    let mut alguno = false;
    for n in &nombres {
        let Ok(resp) = cliente.get(format!("{base}{n}")).send().await else { continue };
        if !resp.status().is_success() {
            continue;
        }
        if let Ok(b) = resp.bytes().await {
            alguno |= std::fs::write(tmp.join(n), &b).is_ok();
        }
    }
    if !alguno {
        let _ = std::fs::remove_dir_all(&tmp);
        return false;
    }
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&tmp, &dir).is_ok()
}

// ------------------------------------------------------------ lectura del vídeo
//
// Lo mismo que hacía `python_scripts/hud_vida.py`, paso por paso y con los
// mismos números: el mismo ffmpeg (recorte de la zona de abajo, 8 fotogramas
// por segundo), los mismos umbrales y el mismo `hud_vida.json`.
// `cv2.imread` y `cv2.resize` con INTER_AREA son los de [`crate::cv`]. Los
// productos de NumPy se hacen aquí en `f64` (ver [`dot`]): no copian el orden
// de sumas de OpenBLAS, que depende de la CPU, así que los parecidos pueden
// diferir del script en menos de 1e-4 (en las pruebas, 7e-7 y el JSON igual).

const FPS: f64 = 8.0;

// Geometría del HUD en fracciones del ALTO: x respecto al centro, y desde abajo.
const BARRA_X: (f64, f64) = (-0.17083, 0.08403);
const BARRA_Y: (f64, f64) = (0.02986, 0.02361);
/// Borde derecho de la fila de efectos.
const EFECTO_DCHA: f64 = 0.09167;
const EFECTO_Y: (f64, f64) = (0.11806, 0.09514);
const EFECTO_LADO: f64 = 0.02292;
const EFECTO_PASO: f64 = 0.02431;
/// Efectos que se miran, de derecha a izquierda.
const HUECOS: usize = 6;
const REGION_X: (f64, f64) = (-0.18, 0.10);
const REGION_Y: (f64, f64) = (0.125, 0.02);

/// Parecido mínimo para dar un efecto por identificado (ver el docstring del script).
const PARECIDO_MIN: f64 = 0.62;
/// Ventaja mínima sobre el mejor icono DISTINTO.
const VENTAJA_MIN: f64 = 0.06;
/// Lado de la imagen con que se comparan los iconos.
const LADO_RASGO: usize = 24;

/// Dónde se mira, en píxeles del recorte que se le pide a ffmpeg.
#[derive(Debug, Clone, PartialEq)]
struct Geometria {
    /// La escala del HUD con que se buscó (la pedida, o 1 si no es razonable).
    escala: f64,
    /// `(x, y, ancho, alto)` del recorte en el vídeo, pares.
    recorte: (i64, i64, i64, i64),
    /// `(x0, x1, y0, y1)` de la barra de vida.
    barra: (i64, i64, i64, i64),
    /// Filas de la fila de efectos.
    efecto_y: (i64, i64),
    /// Columnas `(x0, x1)` de cada hueco de efecto, de derecha a izquierda.
    huecos: [(i64, i64); HUECOS],
    /// Lo que se quita del borde de un efecto antes de compararlo.
    margen: i64,
}

/// Las posiciones del script: todas crecen con el HUD desde su ancla (centro,
/// abajo), y a escala 1 salen idénticas a las de siempre.
fn geometria(ancho: i64, alto: i64, escala_hud: f64) -> Geometria {
    let cx = ancho as f64 / 2.0;
    let escala = if (0.5..=2.0).contains(&escala_hud) { escala_hud } else { 1.0 };
    let alto_hud = alto as f64 * escala;
    let x = |k: f64| (cx + k * alto_hud).round_ties_even() as i64;
    let y = |k: f64| (alto as f64 - k * alto_hud).round_ties_even() as i64;
    // ffmpeg redondea el recorte a pares: pedirlo ya par evita leer filas
    // desplazadas.
    let rx0 = x(REGION_X.0) - x(REGION_X.0).rem_euclid(2);
    let ry0 = y(REGION_Y.0) - y(REGION_Y.0).rem_euclid(2);
    let w = (x(REGION_X.1) - rx0).div_euclid(2) * 2;
    let h = (y(REGION_Y.1) - ry0).div_euclid(2) * 2;
    let (by0, by1) = (y(BARRA_Y.0) - ry0, y(BARRA_Y.1) - ry0);
    let (lado, paso) = (EFECTO_LADO * alto_hud, EFECTO_PASO * alto_hud);
    Geometria {
        escala,
        recorte: (rx0, ry0, w, h),
        barra: (x(BARRA_X.0) - rx0, x(BARRA_X.1) - rx0, by0, by1.max(by0 + 2)),
        efecto_y: (y(EFECTO_Y.0) - ry0, y(EFECTO_Y.1) - ry0),
        huecos: std::array::from_fn(|k| {
            let x1 = ((x(EFECTO_DCHA) - rx0) as f64 - k as f64 * paso).round_ties_even() as i64;
            ((x1 as f64 - lado).round_ties_even() as i64, x1)
        }),
        margen: 2.max((lado * 0.09) as i64),
    }
}

/// Los índices de un corte `[a:b]` de Python sobre `n` elementos: los
/// negativos cuentan desde el final y todo se recorta a `0..n`.
fn corte(a: i64, b: i64, n: usize) -> std::ops::Range<usize> {
    let n = n as i64;
    let ajusta = |i: i64| if i < 0 { (i + n).max(0) } else { i.min(n) };
    let (a, b) = (ajusta(a), ajusta(b));
    a as usize..b.max(a) as usize
}

/// `round(v, d)` de Python: redondeo decimal exacto, al par en el empate.
fn redondear(v: f64, d: usize) -> f64 {
    format!("{v:.d$}").parse().unwrap_or(v)
}

/// Un fotograma BGR `w × h` del recorte.
struct Fotograma<'a> {
    d: &'a [u8],
    w: usize,
    h: usize,
}

impl Fotograma<'_> {
    fn px(&self, y: usize, x: usize) -> [u8; 3] {
        let i = (y * self.w + x) * 3;
        [self.d[i], self.d[i + 1], self.d[i + 2]]
    }

    /// Suma de cada canal y número de píxeles de `[filas, cols]`.
    fn suma(&self, filas: std::ops::Range<usize>, cols: std::ops::Range<usize>) -> ([i64; 3], usize) {
        let mut s = [0i64; 3];
        let mut n = 0;
        for y in filas {
            for x in cols.clone() {
                let p = self.px(y, x);
                for c in 0..3 {
                    s[c] += p[c] as i64;
                }
                n += 1;
            }
        }
        (s, n)
    }
}

/// La vida en milésimas de la barra: hasta la última columna en la que más
/// de la mitad de las filas son verdes. 0 si no hay ninguna.
fn vida_de(fr: &Fotograma, g: &Geometria) -> i64 {
    let (bx0, bx1, by0, by1) = g.barra;
    let (fy, fx) = (corte(by0, by1, fr.h), corte(bx0, bx1, fr.w));
    let filas = fy.len();
    let verde = |[b, v, r]: [u8; 3]| {
        let (b, v, r) = (b as i32, v as i32, r as i32);
        v > 80 && v > r + 35 && v > b + 25
    };
    let ultima = fx
        .clone()
        .enumerate()
        .filter(|&(_, x)| 2 * fy.clone().filter(|&y| verde(fr.px(y, x))).count() > filas)
        .last();
    match ultima {
        Some((j, _)) => (1000.0 * (j + 1) as f64 / (bx1 - bx0) as f64).round_ties_even() as i64,
        None => 0,
    }
}

/// ¿Hay un efecto negativo en el hueco `[ey0:ey1, x0:x1]`? Su marco es de un
/// rojo apagado, por dentro y por fuera mucho más oscuro (ver `es_efecto`
/// en el script). Las medias son las de NumPy: suma exacta entre el número.
fn es_efecto(fr: &Fotograma, g: &Geometria, (x0, x1): (i64, i64)) -> bool {
    let (ey0, ey1) = g.efecto_y;
    let (fy, fx) = (corte(ey0, ey1, fr.h), corte(x0, x1, fr.w));
    let (sh, sw) = (fy.len() as i64, fx.len() as i64);
    let local = |f: std::ops::Range<usize>, c: std::ops::Range<usize>| {
        (fy.start + f.start..fy.start + f.end, fx.start + c.start..fx.start + c.end)
    };
    // Las dos primeras y últimas filas y columnas (las esquinas cuentan dos veces).
    let mut borde = [0i64; 3];
    let mut n = 0;
    for (f, c) in [
        (corte(0, 2, sh as usize), 0..sw as usize),
        (corte(-2, sh, sh as usize), 0..sw as usize),
        (0..sh as usize, corte(0, 2, sw as usize)),
        (0..sh as usize, corte(-2, sw, sw as usize)),
    ] {
        let (f, c) = local(f, c);
        let (s, k) = fr.suma(f, c);
        for i in 0..3 {
            borde[i] += s[i];
        }
        n += k;
    }
    if n == 0 {
        return false;
    }
    let [b, v, r] = borde.map(|s| s as f64 / n as f64);
    let dif = r - if b > v { b } else { v };
    if !((25.0..=90.0).contains(&dif) && r < 170.0) {
        return false;
    }
    let (s, k) = fr.suma(corte(0.max(ey0 - 3), 1.max(ey0 - 1), fr.h), fx.clone());
    if k > 0 && r - s[2] as f64 / (k as f64) < 30.0 {
        return false;
    }
    let (f, c) = local(corte(3, 5, sh as usize), corte(3, -3, sw as usize));
    let (s, k) = fr.suma(f, c);
    k > 0 && r - s[2] as f64 / (k as f64) >= 15.0
}

/// Producto escalar acumulado en `f64`. No copia el orden de las sumas de
/// NumPy/OpenBLAS (que depende de la CPU): el resultado difiere del script en
/// menos de 1e-4, muy por debajo de los umbrales de parecido (0,55-0,95).
fn dot(a: &[f32], b: &[f32]) -> f64 {
    a.iter().zip(b).map(|(&x, &y)| x as f64 * y as f64).sum()
}

/// Vector normalizado de un icono BGR: 24×24 con INTER_AREA, sin media y
/// dividido por su norma (más 1e-6), en `float32` como el script. El
/// parecido de dos es su producto.
fn rasgo(bgr: &[u8], w: usize, h: usize) -> Vec<f32> {
    let p = crate::cv::resize_area(bgr, w, h, 3, LADO_RASGO, LADO_RASGO);
    let mut im: Vec<f32> = p.iter().map(|&v| v as f32).collect();
    let media = (im.iter().map(|&v| v as f64).sum::<f64>() / im.len().max(1) as f64) as f32;
    for v in &mut im {
        *v -= media;
    }
    let d = (dot(&im, &im) as f32).sqrt() + 1e-6f32;
    for v in &mut im {
        *v /= d;
    }
    im
}

/// `(a * b).sum()` de dos rasgos.
fn producto(a: &[f32], b: &[f32]) -> f64 {
    dot(a, b)
}

struct Icono {
    nombre: String,
    rasgo: Vec<f32>,
    /// El nombre del primero que es la misma imagen (o el suyo).
    grupo: String,
}

/// Lo que hace el script con `cv2.imread(f, IMREAD_UNCHANGED)`: con alfa,
/// transparente sobre el fondo oscuro del HUD; en gris, a BGR.
fn a_bgr(im: &crate::cv::Imagen) -> Vec<u8> {
    match im.canales {
        4 => im
            .datos
            .chunks_exact(4)
            .flat_map(|p| {
                let alfa = p[3] as f32 / 255.0;
                [0, 1, 2].map(|c| (p[c] as f32 * alfa) as u8)
            })
            .collect(),
        1 => im.datos.iter().flat_map(|&g| [g, g, g]).collect(),
        _ => im.datos.clone(),
    }
}

/// Los iconos `*.png` de cada rival (en el orden de `sorted(glob(..))`), y
/// agrupados los que son la misma imagen: CommunityDragon repite dibujos
/// (`leblancr` y `leblancrr`), y sin agruparlos la ventaja sobre el segundo
/// saldría cero justo en los que están claros.
fn cargar_iconos(dir: &Path, rivales: &[String]) -> Vec<Icono> {
    let mut iconos: Vec<Icono> = Vec::new();
    for c in rivales {
        // `glob` en Windows: sin distinguir mayúsculas y sin los ocultos.
        let mut nombres: Vec<String> = std::fs::read_dir(dir.join(c))
            .map(|d| {
                d.filter_map(|e| e.ok()?.file_name().into_string().ok())
                    .filter(|n| !n.starts_with('.') && n.to_lowercase().ends_with(".png"))
                    .collect()
            })
            .unwrap_or_default();
        nombres.sort();
        for n in nombres {
            let Some(im) = std::fs::read(dir.join(c).join(&n)).ok().and_then(|b| crate::cv::leer_png(&b)) else {
                continue;
            };
            let base = n.rfind('.').map_or(n.as_str(), |i| &n[..i]);
            iconos.push(Icono { nombre: format!("{c}/{base}"), rasgo: rasgo(&a_bgr(&im), im.ancho, im.alto), grupo: String::new() });
        }
    }
    let mut raices: Vec<bool> = Vec::with_capacity(iconos.len());
    for i in 0..iconos.len() {
        let grupo = (0..i).find(|&j| raices[j] && producto(&iconos[i].rasgo, &iconos[j].rasgo) > 0.95);
        raices.push(grupo.is_none());
        iconos[i].grupo = iconos[grupo.unwrap_or(i)].nombre.clone();
    }
    iconos
}

/// El icono más parecido a `r`: `(parecido, índice, ventaja sobre el mejor de
/// otro grupo)`. Con empate en el máximo gana el primero (el de menor índice):
/// los empates exactos son iconos repetidos del mismo grupo.
fn mejor_icono(r: &[f32], iconos: &[Icono], matriz: &[f32]) -> (f64, usize, f64) {
    let s = matriz_por_vector(matriz, r);
    let i0 = indice_del_maximo(&s);
    let grupo = &iconos[i0].grupo;
    let segundo = (0..s.len())
        .filter(|&j| j != i0 && iconos[j].grupo != *grupo)
        .map(|j| s[j])
        .fold(None, |m: Option<f32>, v| Some(m.map_or(v, |m| if v > m { v } else { m })))
        .map_or(-1.0, |v| v as f64);
    (s[i0] as f64, i0, s[i0] as f64 - segundo)
}

/// `matriz @ r`, con la matriz guardada por filas de `r.len()` valores.
fn matriz_por_vector(matriz: &[f32], r: &[f32]) -> Vec<f32> {
    if r.is_empty() {
        return Vec::new();
    }
    matriz.chunks_exact(r.len()).map(|fila| dot(fila, r) as f32).collect()
}

/// El índice del mayor valor; con empate, el primero.
fn indice_del_maximo(s: &[f32]) -> usize {
    let mut mejor = 0;
    for (i, &v) in s.iter().enumerate() {
        if v > s[mejor] {
            mejor = i;
        }
    }
    mejor
}

/// Un hueco de la fila de efectos y el efecto que lo ocupa ahora.
#[derive(Default)]
struct Hueco {
    ultimo: Option<Vec<f32>>,
    desde: Option<f64>,
    /// `(parecido, grupo, nombre)` de cada fotograma con un parecido claro.
    votos: Vec<(f64, String, String)>,
}

impl Hueco {
    /// El efecto se fue: ¿se identificó? `(t, nombre, parecido)`.
    fn cerrar(&mut self) -> Option<(f64, String, f64)> {
        let votos = std::mem::take(&mut self.votos);
        let desde = self.desde.take();
        self.ultimo = None;
        // Por grupo, en orden de aparición: votos, mejor parecido y su nombre.
        let mut cuenta: Vec<(String, usize, f64, String)> = Vec::new();
        for (parecido, grupo, nombre) in votos {
            let i = match cuenta.iter().position(|c| c.0 == grupo) {
                Some(i) => i,
                None => {
                    cuenta.push((grupo, 0, 0.0, nombre.clone()));
                    cuenta.len() - 1
                }
            };
            let c = &mut cuenta[i];
            c.1 += 1;
            if parecido > c.2 {
                (c.2, c.3) = (parecido, nombre);
            }
        }
        // El primero con más votos y, a igualdad, mejor parecido.
        let (_, n, mejor, nombre) = cuenta.into_iter().reduce(|a, b| if (b.1, b.2) > (a.1, a.2) { b } else { a })?;
        // Un fotograma suelto sólo vale si es muy claro.
        (mejor >= PARECIDO_MIN && (n >= 2 || mejor >= 0.70)).then(|| (desde.unwrap_or(0.0), nombre, redondear(mejor, 3)))
    }
}

/// El mismo efecto salta de hueco cuando aparece otro a su lado: no es un
/// golpe nuevo si ya se apuntó hace menos de 2 s.
fn apuntar(efectos: &mut Vec<(f64, String, f64)>, vistos: &mut std::collections::HashMap<String, f64>, res: Option<(f64, String, f64)>) {
    let Some((t, nombre, parecido)) = res else { return };
    if t - vistos.get(&nombre).copied().unwrap_or(-99.0) < 2.0 {
        return;
    }
    vistos.insert(nombre.clone(), t);
    efectos.push((redondear(t, 3), nombre, parecido));
}

/// `repr` de un `float` de Python, que es como lo escribe `json.dump`.
fn json_float(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    // Los dígitos más cortos que vuelven al mismo número, y su exponente.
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

/// Una cadena como la escribe `json.dump` (`ensure_ascii`): fuera de
/// `' '..='~'`, escapada.
fn json_texto(s: &str) -> String {
    let mut o = String::from('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\u{8}' => o.push_str("\\b"),
            '\u{c}' => o.push_str("\\f"),
            ' '..='~' => o.push(c),
            _ => {
                let mut u = [0u16; 2];
                for x in c.encode_utf16(&mut u) {
                    o.push_str(&format!("\\u{x:04x}"));
                }
            }
        }
    }
    o.push('"');
    o
}

/// Qué leer y adónde escribirlo: los argumentos del script.
pub(crate) struct Lectura<'a> {
    pub ffmpeg: &'a str,
    pub video: &'a str,
    pub salida: &'a Path,
    pub ancho: i64,
    pub alto: i64,
    /// Segundos de vídeo, para el progreso.
    pub duracion: Option<f64>,
    /// Carpeta con una subcarpeta de iconos por campeón.
    pub iconos: Option<&'a Path>,
    /// Campeones rivales, separados por comas.
    pub rivales: &'a str,
    pub escala_hud: f64,
}

#[derive(Debug)]
pub(crate) enum FalloLectura {
    /// No se pudo lanzar ffmpeg.
    Lanzar(std::io::Error),
    /// ffmpeg falló o no se pudo escribir el resultado.
    Leer(String),
    /// Se pidió parar.
    Parada,
}

/// Lo leído: fotogramas, fracción con barra y efectos identificados.
#[derive(Debug)]
pub(crate) struct Resumen {
    pub lecturas: usize,
    pub con_barra: f64,
    pub efectos: usize,
}

/// El filtro de ffmpeg que deja [`FPS`] recortes del HUD por segundo.
fn filtro_de(d: crate::frames::Descodificacion, g: &Geometria) -> String {
    let (x0, y0, w, h) = g.recorte;
    let (elegir, recortar) = (format!("fps={FPS:?}"), format!("crop={w}:{h}:{x0}:{y0}"));
    d.filtro(Some(&elegir), crate::frames::Bajada::Nv12, Some(&recortar)).unwrap_or_default()
}

/// Lee el HUD de un vídeo y deja `hud_vida.json` en `l.salida` (por un
/// `.tmp`, como el script). `parar` se mira en cada fotograma; `lanzado`
/// recibe el PID de ffmpeg (matarlo corta la lectura) y `progreso` el
/// porcentaje cada 80 fotogramas y 100 al acabar. `lector` es el vídeo ya
/// lanzado (el que comparte con el minimapa); sin él se lanza aquí.
pub(crate) fn leer_video(
    l: &Lectura,
    lector: Option<crate::frames::Lector>,
    parar: &dyn Fn() -> bool,
    lanzado: &mut dyn FnMut(u32),
    progreso: &mut dyn FnMut(i64),
) -> Result<Resumen, FalloLectura> {
    let g = geometria(l.ancho, l.alto, l.escala_hud);
    let (_, _, w, h) = g.recorte;
    let rivales: Vec<String> = l.rivales.split(',').map(str::trim).filter(|r| !r.is_empty()).map(str::to_lowercase).collect();
    let iconos = match l.iconos {
        Some(dir) if !rivales.is_empty() => cargar_iconos(dir, &rivales),
        _ => Vec::new(),
    };
    let matriz: Vec<f32> = iconos.iter().flat_map(|i| i.rasgo.iter().copied()).collect();
    if parar() {
        return Err(FalloLectura::Parada);
    }

    let (wu, hu) = (w.max(0) as usize, h.max(0) as usize);
    let mut lector = match lector {
        Some(lector) => lector,
        None => {
            let d = crate::frames::Descodificacion::de(l.ffmpeg, l.video);
            let filtro = filtro_de(d, &g);
            let peticion = crate::frames::Peticion {
                video: l.video,
                loglevel: "error",
                entrada: d.entrada(),
                filtro: Some(&filtro),
                salida: &[],
                pixel: crate::frames::Pixel::Bgr24,
                ancho: wu,
                alto: hu,
            };
            let lector = crate::frames::Lector::lanzar(l.ffmpeg, &peticion, |linea| {
                let linea = String::from_utf8_lossy(linea);
                if !linea.trim().is_empty() {
                    log::info!("hud: ffmpeg: {linea}");
                }
            })
            .map_err(FalloLectura::Lanzar)?;
            if let Some(pid) = lector.id() {
                lanzado(pid);
            }
            lector
        }
    };

    let mut vidas: Vec<i64> = Vec::new();
    let mut efectos: Vec<(f64, String, f64)> = Vec::new();
    let mut huecos: [Hueco; HUECOS] = Default::default();
    let mut vistos = std::collections::HashMap::new();
    let mut ultimo_pct = -1;
    let mut idx = 0usize;
    let mut buf = Vec::new();
    loop {
        if parar() {
            return Err(FalloLectura::Parada);
        }
        match lector.siguiente(&mut buf) {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) => return Err(FalloLectura::Leer(format!("leyendo fotogramas: {e}"))),
        }
        let fr = Fotograma { d: &buf, w: wu, h: hu };
        let t = idx as f64 / FPS;
        idx += 1;
        vidas.push(vida_de(&fr, &g));

        if !iconos.is_empty() {
            for (k, hueco) in huecos.iter_mut().enumerate() {
                let (x0, x1) = g.huecos[k];
                if !es_efecto(&fr, &g, (x0, x1)) {
                    apuntar(&mut efectos, &mut vistos, hueco.cerrar());
                    continue;
                }
                let (fy, fx) = (corte(g.efecto_y.0, g.efecto_y.1, hu), corte(x0, x1, wu));
                let ry = corte(g.margen, -g.margen, fy.len());
                let rx = corte(g.margen, -g.margen, fx.len());
                if ry.is_empty() || rx.is_empty() {
                    // `cv2.resize` de un recorte vacío: el script se caía.
                    return Err(FalloLectura::Leer("el recorte de un efecto sale vacío".into()));
                }
                let mut dentro = Vec::with_capacity(ry.len() * rx.len() * 3);
                for y in ry.clone() {
                    for x in rx.clone() {
                        dentro.extend_from_slice(&fr.px(fy.start + y, fx.start + x));
                    }
                }
                let r = rasgo(&dentro, rx.len(), ry.len());
                if hueco.ultimo.as_ref().is_some_and(|u| producto(&r, u) < 0.6) {
                    apuntar(&mut efectos, &mut vistos, hueco.cerrar());
                }
                if hueco.desde.is_none() {
                    hueco.desde = Some(t);
                }
                let (parecido, i0, ventaja) = mejor_icono(&r, &iconos, &matriz);
                hueco.ultimo = Some(r);
                if parecido >= 0.55 && ventaja >= VENTAJA_MIN {
                    hueco.votos.push((parecido, iconos[i0].grupo.clone(), iconos[i0].nombre.clone()));
                }
            }
        }

        if let Some(dur) = l.duracion.filter(|d| *d > 0.0) {
            if idx % 80 == 0 {
                let pct = ((100.0 * t / dur) as i64).min(99);
                if pct != ultimo_pct {
                    ultimo_pct = pct;
                    progreso(pct);
                }
            }
        }
    }
    for hueco in huecos.iter_mut() {
        apuntar(&mut efectos, &mut vistos, hueco.cerrar());
    }
    if parar() {
        return Err(FalloLectura::Parada);
    }
    let estado = lector.terminar().map_err(|e| FalloLectura::Leer(format!("esperando a ffmpeg: {e}")))?;
    if !estado.success() {
        let codigo = estado.code().map_or("?".to_string(), |c| c.to_string());
        return Err(FalloLectura::Leer(format!("ffmpeg terminó con código {codigo}: el vídeo se leyó a medias")));
    }

    let con_barra = vidas.iter().filter(|v| **v > 0).count() as f64 / vidas.len().max(1) as f64;
    efectos.sort_by(|a, b| a.0.total_cmp(&b.0));
    let lista = |v: Vec<String>| v.join(",");
    // Las claves en el orden del script; `hud_scale` va antes que la serie
    // para que salga en el primer KB (ver `al_dia`).
    let texto = format!(
        "{{\"v\":2,\"fps\":{},\"width\":{},\"height\":{},\"hud_scale\":{},\"hud_ok\":{},\"rivals\":[{}],\"hp\":[{}],\"debuffs\":[{}]}}",
        json_float(FPS),
        l.ancho,
        l.alto,
        json_float(g.escala),
        json_float(redondear(con_barra, 3)),
        lista(rivales.iter().map(|r| json_texto(r)).collect()),
        lista(vidas.iter().map(i64::to_string).collect()),
        lista(
            efectos
                .iter()
                .map(|(t, icono, score)| format!("{{\"t\":{},\"icon\":{},\"score\":{}}}", json_float(*t), json_texto(icono), json_float(*score)))
                .collect()
        ),
    );
    let mut tmp = l.salida.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, texto).map_err(|e| FalloLectura::Leer(format!("escribiendo {}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, l.salida).map_err(|e| FalloLectura::Leer(format!("escribiendo {}: {e}", l.salida.display())))?;
    progreso(100);
    Ok(Resumen { lecturas: vidas.len(), con_barra, efectos: efectos.len() })
}

/// La lectura del HUD de una partida, ya apuntada como en curso y con lo que
/// hace falta para empezar. Al soltarla deja de estar en curso.
pub(crate) struct Encargo {
    id: String,
    ffmpeg: String,
    video: String,
    ancho: i64,
    alto: i64,
    duracion: Option<f64>,
    /// Los rivales con iconos bajados, separados por comas.
    rivales: String,
    escala: f64,
    /// Sustituye a uno leído con otra escala: las barras salieron de sus
    /// peleas (ver `crate::barras::falta`) y se vuelven a leer detrás.
    rehacer: bool,
}

impl Drop for Encargo {
    fn drop(&mut self) {
        if let Ok(mut c) = en_curso().lock() {
            c.remove(&self.id);
        }
    }
}

/// Prepara la lectura del HUD de una partida: la apunta y baja los iconos de
/// los rivales. `None` si ya está leído o leyéndose.
pub(crate) fn encargar(app: &tauri::AppHandle, match_id: &str) -> Result<Option<Encargo>, String> {
    if al_dia(match_id) {
        return Ok(None);
    }
    let meta = crate::storage::get_match_metadata(match_id).map_err(|_| "No se encuentra la partida.")?;
    if !Path::new(&meta.video_path).exists() {
        return Err("El vídeo de esta partida ya no está.".into());
    }
    {
        let mut c = en_curso().lock().map_err(|_| "estado interno corrupto")?;
        if c.contains_key(match_id) {
            return Ok(None);
        }
        c.insert(match_id.to_string(), EnCurso::default());
    }
    let mut e = Encargo {
        id: match_id.to_string(),
        ffmpeg: crate::proc::ffmpeg(app),
        video: meta.video_path.clone(),
        ancho: 1920,
        alto: 1080,
        duracion: None,
        rivales: String::new(),
        escala: escala_de(&meta),
        rehacer: ruta(match_id).exists(),
    };

    let rivales = rivales(match_id);
    let con_iconos: Vec<String> = tauri::async_runtime::block_on(async {
        let mut v = Vec::new();
        for r in &rivales {
            if bajar_iconos(r).await {
                v.push(r.clone());
            }
        }
        v
    });
    e.rivales = con_iconos.join(",");

    let (w, h, dur) = crate::proc::video_info(&e.ffmpeg, &e.video).unwrap_or((1920.0, 1080.0, None));
    (e.ancho, e.alto) = (w as i64, h as i64);
    let duracion = dur.unwrap_or(meta.game_duration as f64 + meta.video_offset.unwrap_or(0.0));
    // Con dos decimales, como se le pasaba al script.
    e.duracion = format!("{duracion:.2}").parse().ok();
    Ok(Some(e))
}

impl Encargo {
    fn geometria(&self) -> Geometria {
        geometria(self.ancho, self.alto, self.escala)
    }

    pub(crate) fn filtro(&self, d: crate::frames::Descodificacion) -> String {
        filtro_de(d, &self.geometria())
    }

    /// Lo que hay que pedirle a ffmpeg para leerlo junto a otra cosa.
    pub(crate) fn salida<'a>(&self, filtro: &'a str) -> crate::frames::Salida<'a> {
        let (_, _, w, h) = self.geometria().recorte;
        // Un segundo por adelantado, para no frenar al minimapa.
        crate::frames::Salida { filtro, ancho: w.max(0) as usize, alto: h.max(0) as usize, cola: FPS as usize }
    }

    /// Lee el HUD y lo guarda. Bloquea hasta que termina. `lector` es el vídeo
    /// ya lanzado por el minimapa, o nada para leerlo por su cuenta.
    pub(crate) fn leer(self, app: &tauri::AppHandle, lector: Option<crate::frames::Lector>) -> Result<(), String> {
        use tauri::Emitter;

        let match_id = self.id.as_str();
        if lector.is_some() {
            if let Some(t) = en_curso().lock().ok().as_mut().and_then(|c| c.get_mut(match_id)) {
                t.compartida = true;
            }
        }
        let (dir, salida) = (dir_iconos(), ruta(match_id));
        let lectura = Lectura {
            ffmpeg: &self.ffmpeg,
            video: &self.video,
            salida: &salida,
            ancho: self.ancho,
            alto: self.alto,
            duracion: self.duracion,
            iconos: (!self.rivales.is_empty()).then_some(dir.as_path()),
            rivales: &self.rivales,
            escala_hud: self.escala,
        };

        log::info!("hud: leyendo el vídeo de {match_id}");
        let parada = || en_curso().lock().ok().and_then(|m| m.get(match_id).map(|t| t.parada)).unwrap_or(false);
        let mut lanzado = |pid: u32| {
            if let Some(t) = en_curso().lock().ok().as_mut().and_then(|c| c.get_mut(match_id)) {
                t.pid = pid;
            }
        };
        // Con el minimapa, el avance que se ve es el suyo: es la misma lectura.
        let compartida = lector.is_some();
        let mut progreso = |pct: i64| {
            if !compartida {
                let _ = app.emit("hud_progress", (match_id.to_string(), pct as f64));
            }
        };
        let r = leer_video(&lectura, lector, &parada, &mut lanzado, &mut progreso);
        let cancelado = parada();
        if let Err(FalloLectura::Lanzar(e)) = &r {
            return Err(format!("No se pudo lanzar el lector del HUD: {e}"));
        }
        let ok = r.is_ok() && ruta(match_id).exists();
        if ok || !compartida {
            let _ = app.emit("hud_progress", (match_id.to_string(), if ok { 100.0 } else { -1.0 }));
        }
        if cancelado {
            return Err("Parada.".into());
        }
        match r {
            Ok(res) if ok => {
                log::info!(
                    "hud: {match_id} leída: {} lecturas, barra en el {:.0}%, {} efectos identificados",
                    res.lecturas,
                    100.0 * res.con_barra,
                    res.efectos
                );
                if self.rehacer {
                    let _ = std::fs::remove_file(crate::barras::ruta(match_id));
                }
                Ok(())
            }
            Ok(_) => Err("No se pudo leer el HUD del vídeo.".into()),
            Err(FalloLectura::Parada) => Err("Parada.".into()),
            Err(FalloLectura::Leer(e)) => {
                log::warn!("hud: falló {match_id}: {e}");
                Err("No se pudo leer el HUD del vídeo.".into())
            }
            Err(FalloLectura::Lanzar(e)) => Err(format!("No se pudo lanzar el lector del HUD: {e}")),
        }
    }
}

/// Lee el HUD de una partida. Bloquea hasta que termina: el lote la llama
/// desde su hilo, y `read_match_hud` desde uno propio.
pub fn procesar(app: &tauri::AppHandle, match_id: &str) -> Result<(), String> {
    match encargar(app, match_id)? {
        Some(e) => e.leer(app, None),
        None => Ok(()),
    }
}

/// Con las peleas ya sabidas, las barras sobre los campeones en ellas (la
/// línea de fuego). Al acabar se avisa otra vez para que la sección se
/// refresque con ella. Bloquea.
pub(crate) fn barras_detras(app: &tauri::AppHandle, match_id: &str) {
    use tauri::Emitter;
    if !crate::barras::falta(app, match_id) {
        return;
    }
    match crate::barras::procesar(app, match_id, &|| false) {
        Ok(()) => {
            let _ = app.emit("hud_progress", (match_id.to_string(), 100.0));
        }
        Err(e) => log::warn!("barras: {match_id}: {e}"),
    }
}

/// Para la lectura de una partida, si la hay.
///
/// Marca la lectura como parada (el bucle lo mira en cada fotograma) y mata
/// su ffmpeg, para no esperar al siguiente fotograma: sin él, el bucle se
/// queda sin fotogramas enseguida.
pub fn cancelar(match_id: &str) {
    let pid = en_curso().lock().ok().and_then(|mut m| {
        let t = m.get_mut(match_id)?;
        t.parada = true;
        Some(t.pid)
    });
    if let Some(pid) = pid.filter(|p| *p != 0) {
        matar(pid);
    }
}

/// Marca como parada la lectura que comparte ffmpeg con el minimapa, si la
/// hay: la para quien lo mata a él. Una lectura propia sigue.
pub(crate) fn parar_compartida(match_id: &str) {
    if let Ok(mut m) = en_curso().lock() {
        if let Some(t) = m.get_mut(match_id).filter(|t| t.compartida) {
            t.parada = true;
        }
    }
}

/// `taskkill /F /T` de un proceso y los suyos.
fn matar(pid: u32) {
    let _ = crate::proc::hide_console(std::process::Command::new("taskkill").args([
        "/F",
        "/T",
        "/PID",
        &pid.to_string(),
    ]))
    .output();
}

pub fn cancelar_todo() {
    let ids: Vec<String> = en_curso().lock().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    for id in ids {
        cancelar(&id);
    }
}

/// Lee el HUD de una sola partida desde el reproductor, sin bloquear.
#[tauri::command]
pub async fn read_match_hud(app: tauri::AppHandle, match_id: String) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/read_match_hud");
    if !falta(&app, &match_id) && !ruta(&match_id).exists() {
        return Err("Esta partida no tiene con qué: falta el vídeo o los datos de Riot.".into());
    }
    std::thread::spawn(move || {
        if let Err(e) = procesar(&app, &match_id) {
            log::warn!("hud: {match_id}: {e}");
            return;
        }
        barras_detras(&app, &match_id);
    });
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// GlobalScale 0 (el de esta máquina) deja la geometría tal cual; el
    /// máximo la hace un 50 % más grande, como en iTero.
    #[test]
    fn la_escala_del_hud_sale_de_global_scale() {
        assert_eq!(escala_hud(0.0), 1.0);
        assert_eq!(escala_hud(0.5), 1.25);
        assert_eq!(escala_hud(1.0), 1.5);
        assert_eq!(escala_hud(7.0), 1.5);
        assert_eq!(escala_hud(-1.0), 1.0);
        assert_eq!(escala_hud(f64::NAN), 1.0);
    }

    /// Los ficheros de antes no traen la escala: se leyeron a 1.
    #[test]
    fn la_escala_leida_sale_de_la_cabecera() {
        assert_eq!(escala_leida(r#"{"v":1,"fps":8.0,"width":2560,"height":1440,"hud_ok":0.93,"hp":[1"#), Some(1.0));
        assert_eq!(escala_leida(r#"{"v":1,"fps":8.0,"width":2560,"height":1440,"hud_scale":1.25,"hud_ok":0.9"#), Some(1.25));
        assert_eq!(escala_leida(r#"{"hud_scale":1.5}"#), Some(1.5));
        assert_eq!(escala_leida(r#"{"hud_scale":"x","hud_ok":0.9"#), None);
    }

    /// Se vuelve a leer lo que se leyó sin rivales por el nombre del campeón,
    /// y una sola vez: la lectura nueva es v2.
    #[test]
    fn lo_leido_sin_rivales_por_el_nombre_se_repite() {
        let con = |visible: &str, id: &str| crate::storage::MatchMetadata {
            champion: visible.into(),
            participants: vec![crate::storage::Participant { champion: id.into(), is_self: true, ..Default::default() }],
            ..Default::default()
        };
        let vacia = r#"{"v":1,"fps":8.0,"hud_ok":0.9,"rivals":[],"hp":[1"#;
        assert!(sin_rivales(vacia, &con("Maestro Yi", "MasterYi")));
        assert!(!sin_rivales(vacia, &con("Gwen", "Gwen")));
        assert!(!sin_rivales(&vacia.replace("\"v\":1", "\"v\":2"), &con("Maestro Yi", "MasterYi")));
        assert!(!sin_rivales(&vacia.replace("[]", "[\"ahri\"]"), &con("Maestro Yi", "MasterYi")));
    }

    /// Las posiciones que calcula el script (apuntadas de Python) en 1440p,
    /// 1080p con y sin HUD más grande, 4K a 1,5 y una escala fuera de rango.
    #[test]
    fn la_geometria_es_la_del_script() {
        let casos: [(i64, i64, f64, f64, (i64, i64, i64, i64), (i64, i64, i64, i64), (i64, i64), [(i64, i64); 6], i64); 5] = [
            (2560, 1440, 1.0, 1.0, (1020, 1260, 404, 150), (14, 381, 137, 146), (10, 43), [(359, 392), (324, 357), (289, 322), (254, 287), (219, 252), (184, 217)], 2),
            (1920, 1080, 1.0, 1.0, (766, 944, 302, 114), (10, 285, 104, 111), (8, 33), [(268, 293), (242, 267), (215, 240), (189, 214), (163, 188), (137, 162)], 2),
            (1920, 1080, 1.25, 1.25, (716, 910, 378, 142), (13, 357, 130, 138), (11, 42), [(337, 368), (304, 335), (271, 302), (239, 270), (206, 237), (173, 204)], 2),
            (3840, 2160, 1.5, 1.5, (1336, 1754, 908, 340), (31, 856, 309, 330), (23, 98), [(807, 881), (728, 802), (649, 723), (571, 645), (492, 566), (413, 487)], 6),
            (1280, 720, 7.0, 1.0, (510, 630, 202, 76), (7, 191, 69, 73), (5, 21), [(179, 196), (161, 178), (144, 161), (126, 143), (109, 126), (91, 108)], 2),
        ];
        for (w, h, e, escala, recorte, barra, efecto_y, huecos, margen) in casos {
            assert_eq!(geometria(w, h, e), Geometria { escala, recorte, barra, efecto_y, huecos, margen }, "{w}x{h} a {e}");
        }
    }

    /// `json.dumps` de Python: floats con `repr` y cadenas con `ensure_ascii`.
    #[test]
    fn json_como_python() {
        for (v, s) in [
            (8.0, "8.0"),
            (1.25, "1.25"),
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (0.987, "0.987"),
            (1e-05, "1e-05"),
            (0.0001, "0.0001"),
            (123456789012345678.0, "1.2345678901234568e+17"),
            (1e16, "1e+16"),
            (9999999999999998.0, "9999999999999998.0"),
            (2.5e-7, "2.5e-07"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1.0 / 3.0, "0.3333333333333333"),
            (100.0, "100.0"),
        ] {
            assert_eq!(json_float(v), s, "{v}");
        }
        assert_eq!(json_texto("a\"b\\c\n\t\u{1}\u{7f} é 😀"), r#""a\"b\\c\n\t\u0001\u007f \u00e9 \ud83d\ude00""#);
        assert_eq!(json_texto("zed/x"), "\"zed/x\"");
    }

    /// Un fotograma `w × h` de un color, con rectángulos `(x0, x1, y0, y1, bgr)` encima.
    fn fotograma(w: usize, h: usize, fondo: [u8; 3], rect: &[(usize, usize, usize, usize, [u8; 3])]) -> Vec<u8> {
        let mut d: Vec<u8> = (0..w * h).flat_map(|_| fondo).collect();
        for &(x0, x1, y0, y1, c) in rect {
            for y in y0..y1 {
                for x in x0..x1 {
                    d[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&c);
                }
            }
        }
        d
    }

    /// La vida es hasta la última columna verde de la barra, en milésimas de
    /// su largo; sin verde, 0.
    #[test]
    fn la_vida_sale_de_la_barra_verde() {
        let g = geometria(2560, 1440, 1.0);
        let (w, h) = (404, 150);
        let (bx0, bx1, by0, by1) = g.barra;
        // Verde en 100 columnas, todas las filas; luego una columna con verde
        // sólo en la mitad de las filas (no cuenta).
        let (x0, y0, y1) = (bx0 as usize, by0 as usize, by1 as usize);
        let d = fotograma(w, h, [20, 20, 20], &[(x0, x0 + 100, y0, y1, [30, 160, 40]), (x0 + 100, x0 + 101, y0, y0 + 4, [30, 160, 40])]);
        let fr = Fotograma { d: &d, w, h };
        // 9 filas: 4 de 9 no pasan de la mitad. 1000·100/367.
        assert_eq!(vida_de(&fr, &g), (1000.0 * 100.0 / (bx1 - bx0) as f64).round() as i64);
        let d = fotograma(w, h, [20, 20, 20], &[]);
        assert_eq!(vida_de(&Fotograma { d: &d, w, h }, &g), 0);
    }

    /// Un efecto de verdad: marco rojo apagado, por dentro y por fuera oscuro.
    /// Con el marco igual que lo de fuera (fuego del campamento), no.
    #[test]
    fn un_efecto_es_un_marco_rojo_apagado() {
        let g = geometria(2560, 1440, 1.0);
        let (w, h) = (404, 150);
        let (x0, x1) = (g.huecos[0].0 as usize, g.huecos[0].1 as usize);
        let (y0, y1) = (g.efecto_y.0 as usize, g.efecto_y.1 as usize);
        let marco = [55, 59, 104];
        let con_marco = |fuera: [u8; 3]| {
            fotograma(w, h, fuera, &[(x0, x1, y0, y1, marco), (x0 + 2, x1 - 2, y0 + 2, y1 - 2, [20, 20, 20])])
        };
        let d = con_marco([10, 10, 10]);
        assert!(es_efecto(&Fotograma { d: &d, w, h }, &g, g.huecos[0]));
        assert!(!es_efecto(&Fotograma { d: &d, w, h }, &g, g.huecos[1]));
        let d = con_marco(marco);
        assert!(!es_efecto(&Fotograma { d: &d, w, h }, &g, g.huecos[0]));
    }

    /// Gana el grupo con más votos (a igualdad, el de mejor parecido) y se
    /// nombra por su mejor voto; un voto suelto sólo vale si pasa de 0,70; el
    /// mismo efecto no se apunta dos veces en menos de 2 s.
    #[test]
    fn los_votos_de_un_hueco() {
        let voto = |p: f64, g: &str, n: &str| (p, g.to_string(), n.to_string());
        let mut h = Hueco { desde: Some(1.125), votos: vec![voto(0.65, "a/q", "a/q"), voto(0.9, "b/w", "b/w"), voto(0.66, "a/q", "a/qq")], ..Default::default() };
        assert_eq!(h.cerrar(), Some((1.125, "a/qq".to_string(), 0.66)));
        assert!(h.votos.is_empty() && h.desde.is_none());
        let mut h = Hueco { desde: Some(2.0), votos: vec![voto(0.69, "a/q", "a/q")], ..Default::default() };
        assert_eq!(h.cerrar(), None);
        let mut h = Hueco { desde: Some(2.0), votos: vec![voto(0.70049, "a/q", "a/q")], ..Default::default() };
        assert_eq!(h.cerrar(), Some((2.0, "a/q".to_string(), 0.7)));
        assert_eq!(Hueco::default().cerrar(), None);

        let (mut efectos, mut vistos) = (Vec::new(), std::collections::HashMap::new());
        for t in [1.0, 2.5, 3.0001, 3.0] {
            apuntar(&mut efectos, &mut vistos, Some((t, "a/q".to_string(), 0.7)));
        }
        // Se apunta con `t` redondeado a milésimas.
        assert_eq!(efectos, [(1.0, "a/q".to_string(), 0.7), (3.0, "a/q".to_string(), 0.7)]);
    }

    /// Lee un vídeo con el lector de Rust, para compararlo con el script:
    /// `LR_HUD_VIDEO`, `LR_HUD_SALIDA`, `LR_HUD_WH` ("2560x1440"), `LR_FFMPEG`
    /// y, si se quieren, `LR_HUD_ICONOS`, `LR_HUD_RIVALES`, `LR_HUD_ESCALA` y
    /// `LR_HUD_DURACION`.
    #[test]
    fn hud_de_un_video() {
        if std::env::var("LR_HUD_VIDEO").is_ok() && std::env::var("LR_MM_CON_HUD").is_err() {
            assert!(leer_de_prueba(None));
        }
    }

    /// La salida del HUD para leerlo junto al minimapa, con las variables de
    /// `hud_de_un_video`: filtro, ancho, alto y cola.
    pub(crate) fn salida_de_prueba(d: crate::frames::Descodificacion) -> (String, usize, usize, usize) {
        let wh = std::env::var("LR_HUD_WH").unwrap();
        let (w, h) = wh.split_once('x').unwrap();
        let escala = std::env::var("LR_HUD_ESCALA").ok().and_then(|e| e.parse().ok()).unwrap_or(1.0);
        let g = geometria(w.parse().unwrap(), h.parse().unwrap(), escala);
        let (_, _, w, h) = g.recorte;
        (filtro_de(d, &g), w as usize, h as usize, FPS as usize)
    }

    pub(crate) fn leer_de_prueba(lector: Option<crate::frames::Lector>) -> bool {
        let var = |k: &str| std::env::var(k).ok();
        let (video, salida, wh, ffmpeg) =
            (var("LR_HUD_VIDEO").unwrap(), var("LR_HUD_SALIDA").unwrap(), var("LR_HUD_WH").unwrap(), var("LR_FFMPEG").unwrap());
        let (w, h) = wh.split_once('x').unwrap();
        let iconos = var("LR_HUD_ICONOS");
        let rivales = var("LR_HUD_RIVALES").unwrap_or_default();
        let lectura = Lectura {
            ffmpeg: &ffmpeg,
            video: &video,
            salida: Path::new(&salida),
            ancho: w.parse().unwrap(),
            alto: h.parse().unwrap(),
            duracion: var("LR_HUD_DURACION").and_then(|d| d.parse().ok()),
            iconos: iconos.as_deref().map(Path::new),
            rivales: &rivales,
            escala_hud: var("LR_HUD_ESCALA").and_then(|e| e.parse().ok()).unwrap_or(1.0),
        };
        let inicio = std::time::Instant::now();
        let r = leer_video(&lectura, lector, &|| false, &mut |_| {}, &mut |_| {});
        println!("hud {r:?} en {:.2} s", inicio.elapsed().as_secs_f64());
        r.is_ok()
    }

    /// Parar a media lectura corta el bucle enseguida (y `Lector` mata a
    /// ffmpeg al soltarse) sin dejar el fichero: `LR_HUD_VIDEO`, `LR_HUD_WH`
    /// y `LR_FFMPEG`.
    #[test]
    fn parar_corta_la_lectura() {
        let (Ok(video), Ok(wh), Ok(ffmpeg)) = (std::env::var("LR_HUD_VIDEO"), std::env::var("LR_HUD_WH"), std::env::var("LR_FFMPEG")) else {
            return;
        };
        let (w, h) = wh.split_once('x').unwrap();
        let dir = std::env::temp_dir().join(format!("lr_hud_parar_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let salida = dir.join("hud_vida.json");
        let lectura = Lectura {
            ffmpeg: &ffmpeg,
            video: &video,
            salida: &salida,
            ancho: w.parse().unwrap(),
            alto: h.parse().unwrap(),
            duracion: None,
            iconos: None,
            rivales: "",
            escala_hud: 1.0,
        };
        let (pid, leidos) = (std::cell::Cell::new(0u32), std::cell::Cell::new(0usize));
        let inicio = std::time::Instant::now();
        let r = leer_video(
            &lectura,
            None,
            &|| {
                leidos.set(leidos.get() + 1);
                leidos.get() > 3
            },
            &mut |p| pid.set(p),
            &mut |_| {},
        );
        let tarda = inicio.elapsed();
        assert!(matches!(r, Err(FalloLectura::Parada)), "{r:?}");
        assert!(pid.get() != 0 && !salida.exists());
        println!("parada tras {} comprobaciones en {:.2} s", leidos.get(), tarda.as_secs_f64());

        // Matar a ffmpeg como `cancelar` (sin la marca) también la corta: se
        // queda sin fotogramas, ffmpeg no acaba bien y no se escribe nada.
        let inicio = std::time::Instant::now();
        let r = leer_video(
            &lectura,
            None,
            &|| false,
            &mut |p| {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    matar(p);
                });
            },
            &mut |_| {},
        );
        let tarda = inicio.elapsed();
        assert!(matches!(r, Err(FalloLectura::Leer(_))), "{r:?}");
        assert!(!salida.exists());
        println!("ffmpeg muerto: {r:?} en {:.2} s", tarda.as_secs_f64());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Los iconos que lee la app, contra `cv2.imread(.., IMREAD_UNCHANGED)`:
    /// `LR_HUD_PNG_CV2` es un JSON `[{"f": ruta, "w", "h", "c", "fnv"}]` (sin
    /// `w` si cv2 no la lee), con el FNV-1a 64 de los bytes de la imagen.
    #[test]
    fn iconos_como_cv2() {
        let Ok(ruta) = std::env::var("LR_HUD_PNG_CV2") else { return };
        let casos: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(ruta).unwrap()).unwrap();
        let fnv = |v: &[u8]| v.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        for c in &casos {
            let f = c["f"].as_str().unwrap();
            let im = crate::cv::leer_png(&std::fs::read(f).unwrap());
            match c.get("w") {
                None => assert!(im.is_none(), "{f}"),
                Some(w) => {
                    let im = im.unwrap_or_else(|| panic!("{f}: no se lee"));
                    let dims = (im.ancho as u64, im.alto as u64, im.canales as u64);
                    assert_eq!(dims, (w.as_u64().unwrap(), c["h"].as_u64().unwrap(), c["c"].as_u64().unwrap()), "{f}");
                    assert_eq!(fnv(&im.datos), c["fnv"].as_str().unwrap().parse::<u64>().unwrap(), "{f}");
                }
            }
        }
        println!("{} iconos iguales que cv2", casos.len());
    }

    #[test]
    fn iconos_repetidos_se_agrupan_y_gana_el_primero() {
        let a: Vec<u8> = (0..30 * 30 * 3).map(|i| ((i * 37) % 251) as u8).collect();
        let b: Vec<u8> = (0..30 * 30 * 3).map(|i| ((i * 91 + 7) % 253) as u8).collect();
        let mk = |n: &str, d: &[u8]| Icono { nombre: n.into(), rasgo: rasgo(d, 30, 30), grupo: String::new() };
        let mut iconos = vec![mk("x/b", &b), mk("x/r", &a), mk("x/rr", &a)];
        let mut raices = Vec::new();
        for i in 0..iconos.len() {
            let g = (0..i).find(|&j| raices[j] && producto(&iconos[i].rasgo, &iconos[j].rasgo) > 0.95);
            raices.push(g.is_none());
            iconos[i].grupo = iconos[g.unwrap_or(i)].nombre.clone();
        }
        assert_eq!(iconos[2].grupo, "x/r");
        let m: Vec<f32> = iconos.iter().flat_map(|i| i.rasgo.clone()).collect();
        let (p, i0, v) = mejor_icono(&rasgo(&a, 30, 30), &iconos, &m);
        assert_eq!(i0, 1);
        assert!((p - 1.0).abs() < 1e-4 && v > 0.06);
    }

    #[test]
    fn el_maximo_con_empate_es_el_primero() {
        assert_eq!(indice_del_maximo(&[0.2, 0.7, 0.7, 0.1]), 1);
        assert_eq!(indice_del_maximo(&[0.9]), 0);
        assert_eq!(matriz_por_vector(&[1.0, 0.0, 0.0, 1.0, 0.5, 0.5], &[0.2, 0.4]), vec![0.2f32, 0.4, 0.3f32]);
    }

    /// Rasgos, parecidos y el mejor icono contra el script en NumPy, con
    /// tolerancia (NumPy suma en el orden de OpenBLAS, que depende de la CPU):
    /// `LR_HUD_NUMPY` es un JSON con `recortes` (`{"bgr": hex, "w", "h",
    /// "rasgo": hex de los f32}`) y `pruebas` (`{"n", "semilla", "s": hex,
    /// "i0", "prod": hex}`): `n` rasgos de los recortes (los de índice
    /// `semilla + k·7 mod total`), el `s = matriz @ r` y `argsort(-s)[0]` con
    /// `r` el de `semilla`, y `(r * rasgo0).sum()`.
    #[test]
    fn rasgos_como_numpy() {
        let Ok(ruta) = std::env::var("LR_HUD_NUMPY") else { return };
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(ruta).unwrap()).unwrap();
        let hex = |s: &str| -> Vec<u8> { (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect() };
        let f32s = |b: Vec<u8>| -> Vec<u32> { b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() };
        let mut rasgos = Vec::new();
        for (i, c) in v["recortes"].as_array().unwrap().iter().enumerate() {
            let (w, h) = (c["w"].as_u64().unwrap() as usize, c["h"].as_u64().unwrap() as usize);
            let r = rasgo(&hex(c["bgr"].as_str().unwrap()), w, h);
            let esperado = f32s(hex(c["rasgo"].as_str().unwrap()));
            assert_eq!(r.len(), esperado.len(), "recorte {i}");
            for (a, b) in r.iter().zip(&esperado) {
                assert!((a - f32::from_bits(*b)).abs() < 1e-4, "recorte {i} ({w}x{h})");
            }
            rasgos.push(r);
        }
        let pruebas = v["pruebas"].as_array().unwrap();
        for p in pruebas {
            let (n, semilla) = (p["n"].as_u64().unwrap() as usize, p["semilla"].as_u64().unwrap() as usize);
            let total = rasgos.len();
            let matriz: Vec<f32> = (0..n).flat_map(|k| rasgos[(semilla + k * 7) % total].iter().copied()).collect();
            let r = &rasgos[semilla % total];
            let s = matriz_por_vector(&matriz, r);
            let esperado: Vec<f32> = f32s(hex(p["s"].as_str().unwrap())).into_iter().map(f32::from_bits).collect();
            for (a, b) in s.iter().zip(&esperado) {
                assert!((a - b).abs() < 1e-4, "n = {n}, semilla {semilla}");
            }
            // Con un máximo único, el mismo icono que el script.
            let max = esperado.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            if esperado.iter().filter(|&&v| (v - max).abs() < 1e-4).count() == 1 {
                assert_eq!(indice_del_maximo(&s) as u64, p["i0"].as_u64().unwrap(), "n = {n}, semilla {semilla}");
            }
            let prod = f32::from_bits(f32s(hex(p["prod"].as_str().unwrap()))[0]) as f64;
            assert!((producto(r, &rasgos[0]) - prod).abs() < 1e-4);
        }
        println!("{} recortes y {} productos iguales que NumPy", rasgos.len(), pruebas.len());
    }
}
