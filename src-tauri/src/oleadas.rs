//! Las oleadas y las decisiones de macro que dependen de ellas.
//!
//! El consejo que llegó por Discord (2026-10-07) era no buscar patrones
//! mágicos sino cosas concretas: "para invadir, las dos líneas de al lado
//! tienen que estar empujadas a tu favor, para que sus laners no puedan rotar
//! a salvar a su jungla". Para eso hace falta saber dónde está cada oleada, y
//! eso lo dice el minimapa: los súbditos son puntitos azules (los tuyos,
//! siempre visibles) y rojos (los rivales, con visión). Los lee [`leer_video`]
//! en los fotogramas clave del vídeo, uno cada ~4 s, y deja `oleadas.json` en
//! la carpeta de la partida. Es el port a Rust de `python_scripts/oleadas.py`,
//! que se queda en el repositorio sólo para comprobar que los dos dan lo mismo.
//!
//! # El macro correcto, escrito
//!
//! Antes de juzgar hay que decir qué es lo correcto. Tres reglas, de las que
//! coinciden todas las guías y que el minimapa puede comprobar:
//!
//! 1. **Invadir** la jungla rival: con los dos carriles cercanos (el del lado
//!    del campamento y mid) empujados a tu favor. Si no, sus laners llegan
//!    antes que los tuyos.
//! 2. **Ganquear**: con la oleada de ese carril de TU lado (el rival
//!    sobreextendido, lejos de su torre). Con la oleada bajo su torre es un
//!    *dive*, mucho más caro.
//! 3. **Objetivos** (dragón, Barón, Heraldo, larvas, Atakhan): con prioridad
//!    en los carriles cercanos (bot y mid para el dragón; top y mid para el
//!    resto) en el minuto previo.
//!
//! "Empujado a tu favor" = el choque de oleadas está pasada la mitad del
//! carril, hacia la base rival. La posición se mide sobre el eje del carril
//! de [`crate::gank`], de 0 (tu base) a 1 (la suya).

use serde::{Deserialize, Serialize};

use crate::gank::Lane;
use crate::riot_api::{MatchDto, TimelineDto};

pub const FICHERO: &str = "oleadas.json";

/// Un súbdito a más de esto del eje no es de ese carril (jungla, río, base).
const RADIO_CARRIL: f64 = 900.0;
/// Alrededor de una torre o inhibidor, lo que se lee es su icono, no súbditos:
/// los rivales tienen el mismo rojo que sus súbditos.
const RADIO_ESTRUCTURA: f64 = 420.0;
/// Por encima, el choque está en su mitad: carril empujado a tu favor.
pub const EMPUJADO: f64 = 0.5;
/// Gank con la oleada en tu lado: el rival está lejos de su torre.
const LADO_PROPIO: f64 = 0.45;
/// Gank con la oleada más allá de esto: bajo su torre exterior, un diveo.
const BAJO_SU_TORRE: f64 = 0.62;
/// Antes de esto no han chocado aún las primeras oleadas.
const PRIMERAS_OLEADAS: f64 = 95.0;

/// Torres, inhibidores y nexos de la Grieta, en coordenadas de juego.
const ESTRUCTURAS: [(f64, f64); 30] = [
    (981.0, 10441.0), (1512.0, 6699.0), (1169.0, 4287.0),
    (5846.0, 6396.0), (5048.0, 4812.0), (3651.0, 3696.0),
    (10504.0, 1029.0), (6919.0, 1483.0), (4281.0, 1253.0),
    (1748.0, 2270.0), (2177.0, 1807.0),
    (1171.0, 3571.0), (3203.0, 3208.0), (3452.0, 1236.0), (1551.0, 1659.0),
    (4318.0, 13875.0), (7943.0, 13411.0), (10481.0, 13650.0),
    (8955.0, 8510.0), (9767.0, 10113.0), (11134.0, 11207.0),
    (13866.0, 4505.0), (13327.0, 8226.0), (13624.0, 10572.0),
    (12611.0, 13084.0), (13052.0, 12612.0),
    (11261.0, 13676.0), (11598.0, 11667.0), (13604.0, 11316.0), (13144.0, 13174.0),
];

#[derive(Deserialize)]
struct Fichero {
    frames: Vec<FrameRaw>,
}

#[derive(Deserialize)]
struct FrameRaw {
    #[serde(default)]
    t: f64,
    a: Vec<[f64; 2]>,
    e: Vec<[f64; 2]>,
}

/// Dónde está el choque de cada carril en un instante: 0 = tu base, 1 = la
/// suya. `None` si no se ve ninguna oleada en ese carril.
#[derive(Debug, Clone, Copy)]
pub struct Instante {
    pub t_game: f64,
    pub carril: [Option<f64>; 3],
}

fn idx(l: Lane) -> usize {
    match l {
        Lane::Top => 0,
        Lane::Mid => 1,
        Lane::Bot => 2,
    }
}

fn percentil(v: &mut [f64], p: f64) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    Some(v[((v.len() - 1) as f64 * p).round() as usize])
}

/// Posición de cada punto en su carril, ya "hacia la base rival" (0..1).
fn por_carril(puntos: &[[f64; 2]], equipo: i32) -> [Vec<f64>; 3] {
    let mut out: [Vec<f64>; 3] = Default::default();
    for &[x, y] in puntos {
        if ESTRUCTURAS.iter().any(|(sx, sy)| (sx - x).hypot(sy - y) < RADIO_ESTRUCTURA) {
            continue;
        }
        if let Some((lane, _, t)) = crate::gank::lane_at(x, y, RADIO_CARRIL) {
            out[idx(lane)].push(if equipo == 100 { t } else { 1.0 - t });
        }
    }
    out
}

/// El choque de un carril con lo que se ve: la punta de tu oleada (la más
/// adelantada, sin el súbdito suelto) y, si se ve, la de la suya. `salida` es
/// hasta dónde llega tu oleada recién salida sin haber chocado: tu torre
/// exterior ([`crate::zonas::torre_exterior_propia`]).
pub fn choque(aliados: &mut [f64], rivales: &mut [f64], salida: f64) -> Option<f64> {
    let tuya = percentil(aliados, 0.9)?;
    match percentil(rivales, 0.1) {
        // Las dos a la vista y cerca: el choque está entre ellas. Lejos, lo
        // de los suyos que se ve es otra oleada (la que acaba de salir de su
        // base, vista por un centinela) y no dice dónde está el choque.
        Some(suya) if (suya - tuya).abs() < 0.25 => Some((tuya + suya) / 2.0),
        // Sólo la tuya, y pegada a tu base: es la que acaba de salir, no
        // donde está el carril. Si la suya estuviera empujando hasta ahí se
        // vería (bajo tus torres tienes visión). Medido en una partida: a los
        // 6 min los tres carriles daban 0,05-0,10 por esto. Vale también con
        // algo suyo a la vista pero lejos: antes esta rama no miraba la
        // salida, y con un icono suyo colado como súbdito (ver
        // `quitar_fijos`) la mitad de las lecturas de top y bot caían detrás
        // de tu torre exterior, junto al inhibidor.
        //
        // El corte estaba en 0,3 del eje, antes de tu torre exterior (0,33-0,36):
        // la oleada nueva que pasaba entre los dos salía como choque, y era el
        // 15 % de las lecturas de top y bot (186 por franja de 0,05 justo
        // pasado el corte frente a 13 justo antes). Un choque de verdad ahí se
        // vería: tus súbditos dan visión de los suyos.
        _ if tuya < salida => None,
        _ => Some(tuya),
    }
}

/// Fotogramas clave a cada lado (~2 min) en los que se mira si un punto se mueve.
const FIJO_VENTANA: usize = 30;
/// Presente en esta parte de la ventana, en la misma celda: es un icono.
const FIJO_PRESENCIA: f64 = 0.5;
const FIJO_CELDA: f64 = 100.0;

/// Un súbdito anda y un icono no. Los de torres e inhibidores rivales tienen
/// el rojo de sus súbditos y se cuelan a 300-800 u de la estructura, fuera de
/// [`RADIO_ESTRUCTURA`]. Medido en las 26 partidas (2026-10-20) con esta
/// ventana: es fijo el 84 % de lo «rival» a menos de 900 u de una estructura,
/// el 6 % de lo rival lejos de ellas, y de lo aliado el 0,0 % cerca y el 0,6 %
/// lejos. La ventana es local porque una torre destruida deja de pintarse.
fn quitar_fijos(frames: &mut [FrameRaw]) {
    let celda = |p: &[f64; 2]| ((p[0] / FIJO_CELDA).round() as i32, (p[1] / FIJO_CELDA).round() as i32);
    for rival in [false, true] {
        let celdas: Vec<std::collections::HashSet<(i32, i32)>> = frames
            .iter()
            .map(|f| if rival { &f.e } else { &f.a }.iter().map(celda).collect())
            .collect();
        let fijas: Vec<std::collections::HashSet<(i32, i32)>> = (0..frames.len())
            .map(|i| {
                let (lo, hi) = (i.saturating_sub(FIJO_VENTANA), (i + FIJO_VENTANA).min(frames.len()));
                let minimo = FIJO_PRESENCIA * (hi - lo) as f64;
                celdas[i]
                    .iter()
                    .copied()
                    .filter(|k| (lo..hi).filter(|&j| celdas[j].contains(k)).count() as f64 >= minimo)
                    .collect()
            })
            .collect();
        for (f, fijas) in frames.iter_mut().zip(fijas) {
            let v = if rival { &mut f.e } else { &mut f.a };
            v.retain(|p| !fijas.contains(&celda(p)));
        }
    }
}

pub fn instantes(raw: &str, equipo: i32, desfase: f64) -> Option<Vec<Instante>> {
    let mut f: Fichero = serde_json::from_str(raw).ok()?;
    quitar_fijos(&mut f.frames);
    Some(
        f.frames
            .into_iter()
            .map(|fr| {
                let mut a = por_carril(&fr.a, equipo);
                let mut e = por_carril(&fr.e, equipo);
                let mut carril = [None; 3];
                for lane in Lane::ALL {
                    let i = idx(lane);
                    carril[i] = choque(&mut a[i], &mut e[i], crate::zonas::torre_exterior_propia(lane, equipo));
                }
                Instante { t_game: fr.t - desfase, carril }
            })
            .collect(),
    )
}

/// El choque de un carril en torno a `t` (segundos de partida): la mediana de
/// lo leído entre `t - antes` y `t + 2`. Con un fotograma clave cada ~4 s
/// suelen entrar 2-3 lecturas.
pub fn en(serie: &[Instante], lane: Lane, t: f64, antes: f64) -> Option<f64> {
    let mut v: Vec<f64> = serie
        .iter()
        .filter(|i| i.t_game >= t - antes && i.t_game <= t + 2.0)
        .filter_map(|i| i.carril[idx(lane)])
        .collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    Some(v[v.len() / 2])
}

#[derive(Debug, Clone, Serialize)]
pub struct LanePush {
    pub lane: &'static str,
    /// 0 = tu base, 1 = la suya. `None`: sin oleada a la vista.
    pub push: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InvadeCheck {
    pub t_game: f64,
    pub t_video: f64,
    pub camp: String,
    pub lanes: Vec<LanePush>,
    /// "prio" (los dos empujados), "half" (uno), "none", "early" (antes de
    /// que choquen las oleadas) o "unknown".
    pub verdict: &'static str,
    pub died: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct GankCheck {
    pub t_game: f64,
    pub t_video: f64,
    pub lane: &'static str,
    pub push: Option<f64>,
    /// "good" (oleada en tu lado), "even", "dive" (bajo su torre), "unknown".
    pub setup: &'static str,
    /// "success", "neutral", "failed".
    pub outcome: &'static str,
    /// La teoría del gank ([`crate::zonas`]), medida al EMPEZAR: cuando pisaste
    /// la línea según tu rastro del vídeo, o `t_game` si no se te ve entrar.
    pub t_start: f64,
    pub start_from_video: bool,
    /// Zona de la oleada: "own_3", "own_2", "center_1", "enemy_2", "enemy_3".
    pub zone: Option<&'static str>,
    /// ¿Oleada en el mejor lado (tu 2)? Sólo top y bot: en mid la teoría no lo marca.
    pub best_side: Option<bool>,
    /// Por dónde entraste: "own_jungle", "river", "enemy_jungle", "mid", "base".
    pub entry: Option<&'static str>,
    /// La región del mapa de la que venías ("q1_west", "river_bot"…).
    pub entry_region: Option<&'static str>,
    /// Zona del rival en el fotograma de la API más cercano (≤ 20 s).
    pub rival_zone: Option<&'static str>,
    /// Tu nivel menos el del rival, y el de tu compañero de su puesto menos el suyo.
    pub level_diff: Option<i32>,
    pub lane_level_diff: Option<i32>,
    pub has_r: bool,
    pub rival_has_r: Option<bool>,
    /// Vida del rival (0..1), sólo si un fotograma de la API cae a ≤ 15 s.
    pub rival_hp: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ObjectiveCheck {
    pub t_game: f64,
    pub t_video: f64,
    /// "DRAGON", "BARON_NASHOR", "RIFTHERALD", "HORDE", "ATAKHAN".
    pub kind: String,
    pub ours: bool,
    pub lanes: Vec<LanePush>,
    /// "prio", "half", "none" o "unknown", con las mismas reglas que la invasión.
    pub verdict: &'static str,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct WavesReport {
    /// "ok", "no_waves" (sin leer), "reading", "unreadable", "no_riot".
    pub status: String,
    pub matches: usize,
    /// `[t_partida, top, mid, bot]`, -1 donde no se vio oleada.
    pub series: Vec<[f32; 4]>,
    pub invades: Vec<InvadeCheck>,
    pub ganks: Vec<GankCheck>,
    pub objectives: Vec<ObjectiveCheck>,
}

fn veredicto(lanes: &[LanePush]) -> &'static str {
    let vistos: Vec<f64> = lanes.iter().filter_map(|l| l.push).collect();
    if vistos.len() < lanes.len() {
        // Con un carril sin leer, sólo se puede afirmar lo que ya es seguro.
        return match vistos.iter().filter(|p| **p >= EMPUJADO).count() {
            0 if !vistos.is_empty() => "none",
            _ => "unknown",
        };
    }
    match vistos.iter().filter(|p| **p >= EMPUJADO).count() {
        n if n == lanes.len() => "prio",
        0 => "none",
        _ => "half",
    }
}

/// Carriles de los que depende un punto de la jungla o del río: el de su lado
/// del mapa (por encima o por debajo de mid) y mid.
fn carriles_de(x: f64, y: f64) -> [Lane; 2] {
    [if y > x { Lane::Top } else { Lane::Bot }, Lane::Mid]
}

fn empujes(serie: &[Instante], lanes: &[Lane], t: f64, antes: f64) -> Vec<LanePush> {
    lanes.iter().map(|&l| LanePush { lane: l.key(), push: en(serie, l, t, antes) }).collect()
}

/// `ruta` es la de [`crate::jungle_route::ruta_de_partida`], la que enseña la
/// pestaña de la ruta: las invasiones salen de ella y no de rehacerla aquí.
/// `pista` es tu rastro del vídeo ([`crate::minimap::Positions::follow`]):
/// con él, cada gank se mide desde que pisaste la línea.
pub fn analizar(
    raw: &str,
    tl: &TimelineDto,
    m: &MatchDto,
    pid: i32,
    desfase: f64,
    ruta: Option<&crate::jungle_route::Route>,
    pista: Option<&[crate::minimap::Fix]>,
) -> WavesReport {
    let Some(yo) = m.info.participants.get((pid - 1) as usize) else {
        return WavesReport { status: "no_riot".into(), ..Default::default() };
    };
    let equipo = yo.teamId;
    let Some(serie) = instantes(raw, equipo, desfase) else {
        return WavesReport { status: "unreadable".into(), ..Default::default() };
    };
    let mut r = WavesReport { status: "ok".into(), matches: 1, ..Default::default() };
    r.series = serie
        .iter()
        .filter(|i| i.t_game >= 0.0)
        .map(|i| {
            let f = |v: Option<f64>| v.map(|x| ((x * 1000.0).round() / 1000.0) as f32).unwrap_or(-1.0);
            [i.t_game as f32, f(i.carril[0]), f(i.carril[1]), f(i.carril[2])]
        })
        .collect();

    let muertes = crate::jungle_route::muertes(tl, pid);

    // 1. Invasiones: campamentos tuyos hechos en la jungla rival. TODAS las de
    // la ruta, una por una, para que `invades.len() == ruta.invades` siempre:
    // si no, la pestaña de la ruta y la de las oleadas cuentan cosas distintas.
    //
    // Tampoco se filtran por el acuerdo de la ruta (antes sí, con
    // `ACUERDO_MIN`): con una ruta dudosa la pestaña de la ruta ya lo avisa y
    // sigue enseñando sus invasiones, y quitarlas sólo aquí daba un número
    // distinto en cada sitio para la misma partida. Lo dudoso es la ruta, no
    // el empuje de los carriles, que sale del minimapa por su lado.
    if let Some(ruta) = ruta {
        let rival = if equipo == 100 { 200 } else { 100 };
        for c in ruta.clears.iter().filter(|c| c.side == "enemy") {
            // Un campamento sin posición conocida no tiene carriles cercanos
            // que mirar, pero la invasión existió: sale como "unknown".
            let sitio = crate::jungle_route::posicion_campamento(&c.camp, rival);
            let lanes = sitio.map(|(x, y)| empujes(&serie, &carriles_de(x, y), c.start, 8.0)).unwrap_or_default();
            let verdict = if c.start < PRIMERAS_OLEADAS {
                "early"
            } else if sitio.is_none() {
                "unknown"
            } else {
                veredicto(&lanes)
            };
            let died = muertes.iter().any(|(d, _, _)| *d >= c.start - 2.0 && *d <= c.end + 15.0);
            r.invades.push(InvadeCheck {
                t_game: c.start,
                t_video: c.start + desfase,
                camp: c.camp.clone(),
                lanes,
                verdict,
                died,
            });
        }
    }

    // 2. Ganks.
    for g in crate::gank::detect(tl, pid, &m.info.participants) {
        let push = en(&serie, g.lane, g.time, 8.0);
        let setup = match push {
            None => "unknown",
            Some(p) if p <= LADO_PROPIO => "good",
            Some(p) if p >= BAJO_SU_TORRE => "dive",
            Some(_) => "even",
        };
        let c = crate::zonas::contexto(tl, &m.info.participants, pid, &g, Some(&serie), pista);
        r.ganks.push(GankCheck {
            t_game: g.time,
            t_video: g.time + desfase,
            lane: g.lane.key(),
            push,
            setup,
            outcome: g.outcome.key(),
            t_start: c.inicio,
            start_from_video: c.inicio_con_video,
            zone: c.zona_oleada.map(|z| z.key()),
            best_side: c.zona_oleada.zip(crate::zonas::mejor_lado(g.lane)).map(|(z, m)| z == m),
            entry: c.region_entrada.map(|reg| crate::zonas::entrada(reg, equipo).key()),
            entry_region: c.region_entrada.map(|reg| reg.key()),
            rival_zone: c.zona_rival.map(|z| z.key()),
            level_diff: c.nivel_rival.map(|n| c.nivel_tuyo - n),
            lane_level_diff: c.nivel_aliado.zip(c.nivel_rival).map(|(a, n)| a - n),
            has_r: c.r_tuya,
            rival_has_r: c.r_rival,
            rival_hp: c.vida_rival.map(|v| (v * 100.0).round() / 100.0),
        });
    }

    // 3. Objetivos: la prioridad se mira en el minuto previo, cuando se monta.
    for ev in tl.info.frames.iter().flat_map(|f| f.events.iter()) {
        if ev.event_type != "ELITE_MONSTER_KILL" || ev.desaparecio() {
            continue;
        }
        let Some(kind) = ev.monsterType.clone() else { continue };
        let t = ev.timestamp as f64 / 1000.0;
        // Cada larva del vacío es un evento: tres seguidos son un objetivo.
        if r.objectives.iter().any(|o| o.kind == kind && t - o.t_game < 90.0) {
            continue;
        }
        let lanes: &[Lane] = if kind == "DRAGON" { &[Lane::Bot, Lane::Mid] } else { &[Lane::Top, Lane::Mid] };
        let lanes = empujes(&serie, lanes, t - 15.0, 45.0);
        r.objectives.push(ObjectiveCheck {
            t_game: t,
            t_video: t + desfase,
            kind,
            ours: ev.killerTeamId == equipo,
            verdict: veredicto(&lanes),
            lanes,
        });
    }
    r
}

pub fn ruta(match_id: &str) -> std::path::PathBuf {
    crate::storage::get_match_dir(match_id).join(FICHERO)
}

// ------------------------------------------------------------ lectura del vídeo
//
// Lo mismo que hacía `python_scripts/oleadas.py`, paso por paso y con los
// mismos números: mismo ffmpeg, mismos umbrales y el mismo `oleadas.json`.
// Las tres piezas de OpenCV que usaba (`cvtColor` a HSV, `inRange` y
// `connectedComponentsWithStats`) están hechas a mano abajo, con su aritmética.

const MAPA: f64 = 14870.0;

/// Diámetro de un súbdito en fracción del ancho del minimapa (10 px de 532 en 1440p).
const PUNTO: f64 = 0.0188;

type Hsv = [u8; 3];

/// Colores medidos en el minimapa (HSV de OpenCV, tono 0..180): azul
/// (206,147,74) BGR, tono 104 (las torres aliadas son 97-98: se quedan fuera
/// por el tono); rojo (37,43,159)-(45,53,205), igual que las torres rivales:
/// esas se quitan por posición al analizar.
const AZUL: (Hsv, Hsv) = ([100, 120, 140], [112, 235, 255]);
const ROJO_1: (Hsv, Hsv) = ([0, 140, 100], [7, 255, 255]);
const ROJO_2: (Hsv, Hsv) = ([172, 140, 100], [180, 255, 255]);

const HSV_SHIFT: i32 = 12;

/// Las tablas de `RGB2HSV_b` de OpenCV: `saturate_cast<int>` redondea al par.
fn tablas_hsv() -> &'static ([i32; 256], [i32; 256]) {
    static T: std::sync::OnceLock<([i32; 256], [i32; 256])> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let (mut s, mut h) = ([0i32; 256], [0i32; 256]);
        for i in 1..256 {
            s[i] = ((255 << HSV_SHIFT) as f64 / i as f64).round_ties_even() as i32;
            h[i] = ((180 << HSV_SHIFT) as f64 / (6.0 * i as f64)).round_ties_even() as i32;
        }
        (s, h)
    })
}

/// `cv2.cvtColor(.., COLOR_BGR2HSV)` de un píxel de 8 bits: H en 0..180, con
/// la aritmética entera de OpenCV (no la fórmula en coma flotante).
fn bgr_a_hsv(b: u8, g: u8, r: u8) -> Hsv {
    let (t_s, t_h) = tablas_hsv();
    let (b, g, r) = (b as i32, g as i32, r as i32);
    let v = b.max(g).max(r);
    let diff = v - b.min(g).min(r);
    let vr = if v == r { -1 } else { 0 };
    let vg = if v == g { -1 } else { 0 };
    let s = (diff * t_s[v as usize] + (1 << (HSV_SHIFT - 1))) >> HSV_SHIFT;
    let h = (vr & (g - b)) + (!vr & ((vg & (b - r + 2 * diff)) + (!vg & (r - g + 4 * diff))));
    let mut h = (h * t_h[diff as usize] + (1 << (HSV_SHIFT - 1))) >> HSV_SHIFT;
    if h < 0 {
        h += 180;
    }
    [h as u8, s as u8, v as u8]
}

/// `cv2.inRange`: los dos extremos entran.
fn en_rango(p: Hsv, (lo, hi): (Hsv, Hsv)) -> bool {
    (0..3).all(|i| lo[i] <= p[i] && p[i] <= hi[i])
}

/// Las estadísticas de `connectedComponentsWithStats` de una mancha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Componente {
    x: i32,
    y: i32,
    ancho: i32,
    alto: i32,
    area: i32,
}

/// Manchas de una máscara con 8-conectividad, sin el fondo, en el orden de las
/// etiquetas de OpenCV. Su algoritmo (Spaghetti, y antes BBDT) recorre la
/// imagen en bloques de 2×2 y numera cada mancha por el primer bloque en que
/// aparece; aquí se ordena por lo mismo. El orden importa: es el de los
/// puntos en `oleadas.json`.
fn componentes(m: &[bool], w: usize, h: usize) -> Vec<Componente> {
    let mut visto = vec![false; w * h];
    let mut pila = Vec::new();
    let mut out: Vec<(usize, Componente)> = Vec::new();
    let bloques_fila = w.div_ceil(2);
    for inicio in 0..w * h {
        if !m[inicio] || visto[inicio] {
            continue;
        }
        visto[inicio] = true;
        pila.push(inicio);
        let (mut x0, mut y0, mut x1, mut y1, mut area, mut bloque) = (w, h, 0, 0, 0, usize::MAX);
        while let Some(i) = pila.pop() {
            let (x, y) = (i % w, i / w);
            area += 1;
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            bloque = bloque.min((y / 2) * bloques_fila + x / 2);
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = ny * w + nx;
                    if m[j] && !visto[j] {
                        visto[j] = true;
                        pila.push(j);
                    }
                }
            }
        }
        let c = Componente {
            x: x0 as i32,
            y: y0 as i32,
            ancho: (x1 - x0 + 1) as i32,
            alto: (y1 - y0 + 1) as i32,
            area,
        };
        out.push((bloque, c));
    }
    out.sort_by_key(|(b, _)| *b);
    out.into_iter().map(|(_, c)| c).collect()
}

/// Centros de súbdito de una máscara de color, en píxeles del recorte.
///
/// Los súbditos de una oleada se tocan y forman cadenas: una mancha delgada
/// (de grosor ~ un punto) y larga se trocea en puntos cada `d`. Lo que es
/// grueso (torres, iconos de campeón) o hueco (aros, inhibidores) se descarta.
fn puntos(m: &[bool], w: usize, h: usize, d: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for c in componentes(m, w, h) {
        let (bw, bh) = (c.ancho as f64, c.alto as f64);
        let (menor, mayor) = (bw.min(bh), bw.max(bh));
        if menor < 0.5 * d || menor > 1.45 * d || mayor > 9.0 * d {
            continue;
        }
        if (c.area as f64) < 0.35 * d * d || (c.area as f64 / (c.ancho * c.alto) as f64) < 0.5 {
            continue;
        }
        let k = ((mayor / d).round_ties_even() as i64).max(1);
        for j in 0..k {
            let f = (j as f64 + 0.5) / k as f64;
            if c.ancho >= c.alto {
                out.push((c.x as f64 + f * bw, c.y as f64 + bh / 2.0));
            } else {
                out.push((c.x as f64 + bw / 2.0, c.y as f64 + f * bh));
            }
        }
    }
    out
}

/// Los súbditos aliados (azules) y rivales (rojos) de un recorte BGR `w × h`.
fn detectar(fr: &[u8], w: usize, h: usize, d: f64) -> (Vec<(f64, f64)>, Vec<(f64, f64)>) {
    let mut azul = vec![false; w * h];
    let mut rojo = vec![false; w * h];
    for (i, px) in fr.chunks_exact(3).take(w * h).enumerate() {
        let hsv = bgr_a_hsv(px[0], px[1], px[2]);
        azul[i] = en_rango(hsv, AZUL);
        rojo[i] = en_rango(hsv, ROJO_1) || en_rango(hsv, ROJO_2);
    }
    (puntos(&azul, w, h, d), puntos(&rojo, w, h, d))
}

/// Un punto del recorte en coordenadas de juego (0..14870, y hacia arriba),
/// redondeado como `round` de Python: al par.
fn a_mapa((cx, cy): (f64, f64), w: usize, h: usize) -> [i64; 2] {
    [
        (cx / w as f64 * MAPA).round_ties_even() as i64,
        ((1.0 - cy / h as f64) * MAPA).round_ties_even() as i64,
    ]
}

/// `round(t, 2)` de Python: redondeo decimal exacto, al par en el empate.
/// El formateo de Rust con precisión hace lo mismo.
fn redondear_2(t: f64) -> f64 {
    format!("{t:.2}").parse().unwrap_or(t)
}

/// El instante de una línea de `showinfo`: lo que casa con
/// `pts_time:\s*([0-9.]+)`. `Some(Err)` si casa pero no es un número ("1.2.3").
fn pts_time(linea: &[u8]) -> Option<Result<f64, ()>> {
    const CLAVE: &[u8] = b"pts_time:";
    let mut desde = 0;
    while let Some(p) = linea[desde..].windows(CLAVE.len()).position(|v| v == CLAVE) {
        let mut i = desde + p + CLAVE.len();
        while i < linea.len() && matches!(linea[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
            i += 1;
        }
        let n = linea[i..].iter().take_while(|c| c.is_ascii_digit() || **c == b'.').count();
        if n > 0 {
            let s = std::str::from_utf8(&linea[i..i + n]).unwrap_or("");
            return Some(s.parse::<f64>().map_err(|_| ()));
        }
        desde += p + 1;
    }
    None
}

#[derive(Serialize)]
struct FrameJson {
    a: Vec<[i64; 2]>,
    e: Vec<[i64; 2]>,
    t: f64,
}

/// Las claves en el orden en que las escribía el script.
#[derive(Serialize)]
struct OleadasJson {
    v: u32,
    width: i64,
    height: i64,
    rect: [f64; 4],
    frames: Vec<FrameJson>,
}

#[derive(Debug)]
pub(crate) enum FalloLectura {
    /// No se pudo lanzar ffmpeg.
    Lanzar(std::io::Error),
    /// ffmpeg falló, faltan instantes o no se pudo escribir el resultado.
    Leer(String),
}

/// Lee las oleadas de un vídeo `ancho × alto` y las deja en `salida`. `mm` es
/// el recorte del minimapa, ya válido. Devuelve fotogramas leídos y súbditos
/// aliados y rivales en total.
pub(crate) fn leer_video(
    ffmpeg: &str,
    video: &str,
    salida: &std::path::Path,
    ancho: i64,
    alto: i64,
    mm: crate::minimap::Rect,
) -> Result<(usize, usize, usize), FalloLectura> {
    let x0 = (ancho as f64 * mm.0) as i64;
    let y0 = (alto as f64 * mm.2) as i64;
    let w = ((ancho as f64 * mm.1) as i64 - x0).div_euclid(2) * 2;
    let h = ((alto as f64 * mm.3) as i64 - y0).div_euclid(2) * 2;
    if w <= 0 || h <= 0 {
        return Err(FalloLectura::Leer(format!("recorte vacío ({w}x{h})")));
    }
    let (w, h) = (w as usize, h as usize);
    let d = PUNTO * w as f64;

    // `showinfo` dice el instante de cada fotograma: con sólo los clave, el
    // paso no es fijo y no se puede contar fotogramas.
    let filtro = format!("crop={w}:{h}:{x0}:{y0},showinfo");
    let peticion = crate::frames::Peticion {
        video,
        loglevel: "info",
        entrada: &["-skip_frame", "nokey"],
        filtro: Some(&filtro),
        salida: &["-fps_mode", "passthrough"],
        pixel: crate::frames::Pixel::Bgr24,
        ancho: w,
        alto: h,
    };
    // El script dejaba de apuntar instantes si uno no se entendía (su hilo
    // moría con la excepción): lo mismo aquí.
    let tiempos = std::sync::Arc::new(std::sync::Mutex::new((Vec::<f64>::new(), false)));
    let t2 = tiempos.clone();
    let mut lector = crate::frames::Lector::lanzar(ffmpeg, &peticion, move |linea| {
        let Ok(mut t) = t2.lock() else { return };
        if t.1 {
            return;
        }
        match pts_time(linea) {
            Some(Ok(v)) => t.0.push(v),
            Some(Err(())) => t.1 = true,
            None => {}
        }
    })
    .map_err(FalloLectura::Lanzar)?;

    let mut frames = Vec::new();
    let mut buf = Vec::new();
    loop {
        match lector.siguiente(&mut buf) {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) => return Err(FalloLectura::Leer(format!("leyendo fotogramas: {e}"))),
        }
        let (aliados, rivales) = detectar(&buf, w, h, d);
        frames.push(FrameJson {
            a: aliados.into_iter().map(|p| a_mapa(p, w, h)).collect(),
            e: rivales.into_iter().map(|p| a_mapa(p, w, h)).collect(),
            t: 0.0,
        });
    }
    let estado = lector.terminar().map_err(|e| FalloLectura::Leer(format!("esperando a ffmpeg: {e}")))?;
    let tiempos = std::mem::take(&mut tiempos.lock().map_err(|_| FalloLectura::Leer("estado interno corrupto".into()))?.0);
    if !estado.success() || tiempos.len() < frames.len() {
        return Err(FalloLectura::Leer(format!(
            "ffmpeg terminó con código {:?} ({} fotogramas, {} instantes)",
            estado.code(),
            frames.len(),
            tiempos.len()
        )));
    }
    for (f, t) in frames.iter_mut().zip(&tiempos) {
        f.t = redondear_2(*t);
    }
    let n = frames.len();
    let n_a = frames.iter().map(|f| f.a.len()).sum();
    let n_e = frames.iter().map(|f| f.e.len()).sum();
    let json = OleadasJson { v: 1, width: ancho, height: alto, rect: [mm.0, mm.1, mm.2, mm.3], frames };
    let texto = serde_json::to_string(&json).map_err(|e| FalloLectura::Leer(e.to_string()))?;
    let mut tmp = salida.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    std::fs::write(&tmp, texto).map_err(|e| FalloLectura::Leer(format!("escribiendo {}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, salida).map_err(|e| FalloLectura::Leer(format!("escribiendo {}: {e}", salida.display())))?;
    Ok((n, n_a, n_e))
}

fn leyendo() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> = std::sync::OnceLock::new();
    M.get_or_init(Default::default)
}

/// ¿Están leídas, y con el recorte del minimapa que toca a la partida? Unas
/// leídas con otro recorte tienen los puntos en otro sitio del mapa (ver
/// `minimap::mismo_recorte`); volver a leerlas son segundos.
fn al_dia(match_id: &str) -> bool {
    let r = ruta(match_id);
    r.exists() && crate::minimap::medido_con_su_recorte(&r, match_id)
}

/// ¿Se pueden leer las oleadas de esta partida y aún no se ha hecho?
pub fn falta(_app: &tauri::AppHandle, match_id: &str) -> bool {
    if al_dia(match_id) {
        return false;
    }
    let Ok(meta) = crate::storage::get_match_metadata(match_id) else { return false };
    !meta.is_vod
        && meta.video_offset.is_some()
        && std::path::Path::new(&meta.video_path).exists()
        && crate::storage::get_raw_match_path(match_id).exists()
}

/// Lee las oleadas de una partida. Bloquea, pero son segundos: sólo se
/// descodifican los fotogramas clave.
pub fn procesar(app: &tauri::AppHandle, match_id: &str) -> Result<(), String> {
    if al_dia(match_id) {
        return Ok(());
    }
    let meta = crate::storage::get_match_metadata(match_id).map_err(|_| "No se encuentra la partida.")?;
    if !leyendo().lock().map_err(|_| "estado interno corrupto")?.insert(match_id.to_string()) {
        return Ok(());
    }
    let ffmpeg = crate::proc::ffmpeg(app);
    let (w, h, _) = crate::proc::video_info(&ffmpeg, &meta.video_path).unwrap_or((1920.0, 1080.0, None));
    // Un recorte que no vale se cambia por el fijo, como hacía el script con
    // el que no le llegaba (`minimap::pasar_rect`).
    let rect = crate::minimap::rect_de(&meta);
    let rect = if crate::minimap::rect_valido(rect) {
        rect
    } else {
        log::warn!("minimapa: recorte no válido {rect:?}; las oleadas usan el fijo");
        crate::minimap::RECT_FIJO
    };
    let leido = leer_video(&ffmpeg, &meta.video_path, &ruta(match_id), w as i64, h as i64, rect);
    if let Ok(mut l) = leyendo().lock() {
        l.remove(match_id);
    }
    match leido {
        Ok((n, n_a, n_e)) => {
            log::info!("oleadas: {match_id}: {n} fotogramas clave, {n_a} súbditos aliados y {n_e} rivales");
            Ok(())
        }
        Err(FalloLectura::Leer(e)) => {
            log::warn!("oleadas: falló {match_id}: {e}");
            Err("No se pudieron leer las oleadas del vídeo.".into())
        }
        Err(FalloLectura::Lanzar(e)) => Err(format!("No se pudo lanzar el lector de oleadas: {e}")),
    }
}

pub fn pendientes(app: &tauri::AppHandle) -> Vec<String> {
    crate::storage::load_all_matches()
        .into_iter()
        .filter(|m| !m.is_vod && m.riot_match_id.is_some())
        .filter(|m| falta(app, &m.id))
        .map(|m| m.id)
        .collect()
}

fn estado(s: &str) -> WavesReport {
    WavesReport { status: s.into(), ..Default::default() }
}

fn de_partida(match_id: &str) -> WavesReport {
    if leyendo().lock().map(|l| l.contains(match_id)).unwrap_or(false) {
        return estado("reading");
    }
    let Ok(raw) = std::fs::read_to_string(ruta(match_id)) else { return estado("no_waves") };
    let (Some(rm), Some(rtl), Ok(meta)) = (
        crate::storage::load_raw_match(match_id),
        crate::storage::load_raw_timeline(match_id),
        crate::storage::get_match_metadata(match_id),
    ) else {
        return estado("no_riot");
    };
    let (Ok(m), Ok(tl)) = (serde_json::from_str::<MatchDto>(&rm), serde_json::from_str::<TimelineDto>(&rtl)) else {
        return estado("no_riot");
    };
    let Some(pid) = crate::jugador::participant_id(&meta, &m.info.participants) else {
        return estado("no_riot");
    };
    // La ruta de la pestaña de la ruta (caché incluida), no una rehecha aquí.
    let ruta = crate::jungle_route::ruta_de_partida(match_id);
    let pista = crate::minimap::Positions::load(match_id)
        .filter(|p| p.self_participant_id == pid)
        .map(|p| p.follow(&crate::minimap::anclas_de(&tl, pid)))
        .filter(|p| !p.is_empty());
    analizar(&raw, &tl, &m, pid, meta.video_offset.unwrap_or(0.0), ruta.as_ref(), pista.as_deref())
}

/// Oleadas y macro de una partida. Si faltan por leer y se puede, las lee
/// (son segundos) antes de contestar.
#[tauri::command]
pub async fn get_waves(app: tauri::AppHandle, match_id: String) -> WavesReport {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_waves");
    tokio::task::spawn_blocking(move || {
        if falta(&app, &match_id) {
            if let Err(e) = procesar(&app, &match_id) {
                log::warn!("oleadas: {match_id}: {e}");
            }
        }
        de_partida(&match_id)
    })
    .await
    .unwrap_or_else(|_| estado("no_riot"))
}

const PARTIDAS_HISTORIAL: usize = 15;

/// Lo mismo sobre tus últimas partidas con las oleadas leídas, sin la serie.
/// El cálculo de [`get_waves_career`], sin memo.
pub async fn calcular_waves_career() -> WavesReport {
    tokio::task::spawn_blocking(|| {
        let mut total = estado("no_waves");
        for m in crate::storage::load_all_matches().into_iter().filter(|m| !m.is_vod) {
            if total.matches >= PARTIDAS_HISTORIAL {
                break;
            }
            if !ruta(&m.id).exists() {
                continue;
            }
            let r = de_partida(&m.id);
            if r.status != "ok" {
                continue;
            }
            total.status = "ok".into();
            total.matches += 1;
            total.invades.extend(r.invades);
            total.ganks.extend(r.ganks);
            total.objectives.extend(r.objectives);
        }
        total
    })
    .await
    .unwrap_or_else(|_| estado("no_riot"))
}

/// Guardado en el índice (`crate::indice`): si la biblioteca no ha cambiado
/// desde la última vez, se devuelve sin recalcular.
#[tauri::command]
pub async fn get_waves_career() -> Box<serde_json::value::RawValue> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_waves_career");
    crate::indice::memo_async("waves_career", calcular_waves_career).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_choque_esta_entre_las_dos_puntas() {
        let salida = crate::zonas::torre_exterior_propia(Lane::Bot, 100);
        let mut a = vec![0.3, 0.42, 0.45, 0.46];
        let mut e = vec![0.5, 0.52, 0.7];
        let c = choque(&mut a, &mut e, salida).unwrap();
        assert!((c - 0.48).abs() < 0.01, "{c}");
        // Sin los suyos a la vista, la punta de la tuya.
        assert_eq!(choque(&mut [0.6, 0.62], &mut [], salida), Some(0.62));
        assert_eq!(choque(&mut [], &mut [0.4], salida), None);
        // Tu oleada recién salida no es el choque, se vea o no algo suyo
        // lejos, y aunque ya haya pasado el 0,3 del eje.
        assert_eq!(choque(&mut [0.04, 0.06], &mut [], salida), None);
        assert_eq!(choque(&mut [0.04, 0.06], &mut [0.84], salida), None);
        assert_eq!(choque(&mut [0.30, 0.32], &mut [], salida), None);
        // Con la suya pegada sí hay choque, aunque sea detrás de tu torre.
        assert!(choque(&mut [0.30, 0.32], &mut [0.34], salida).is_some());
    }

    #[test]
    fn un_punto_que_no_se_mueve_es_un_icono() {
        // Un rojo fijo a 500 u de la torre exterior roja de bot (fuera del
        // radio de estructura) y un súbdito rojo que avanza por mid.
        let frames: Vec<String> = (0..40)
            .map(|i| {
                let x = 5000 + 60 * i;
                format!(r#"{{"t":{},"a":[],"e":[[13900,4000],[{x},{x}]]}}"#, 100 + 4 * i)
            })
            .collect();
        let mut f: Fichero = serde_json::from_str(&format!(r#"{{"frames":[{}]}}"#, frames.join(","))).unwrap();
        quitar_fijos(&mut f.frames);
        assert!(f.frames.iter().all(|fr| fr.e.len() == 1 && fr.e[0][0] != 13900.0));
    }

    #[test]
    fn veredictos() {
        let l = |p: Option<f64>| LanePush { lane: "top", push: p };
        assert_eq!(veredicto(&[l(Some(0.6)), l(Some(0.55))]), "prio");
        assert_eq!(veredicto(&[l(Some(0.6)), l(Some(0.3))]), "half");
        assert_eq!(veredicto(&[l(Some(0.2)), l(Some(0.3))]), "none");
        assert_eq!(veredicto(&[l(Some(0.2)), l(None)]), "none");
        assert_eq!(veredicto(&[l(Some(0.7)), l(None)]), "unknown");
    }

    #[test]
    fn el_icono_de_una_torre_no_es_un_subdito() {
        // Encima de la torre exterior de top azul y en mitad de top.
        let p = por_carril(&[[1000.0, 10400.0], [2300.0, 12700.0]], 100);
        assert_eq!(p[0].len(), 1);
    }

    /// Las invasiones de las oleadas son las de la ruta, todas: también con la
    /// ruta dudosa, con un campamento sin posición conocida y antes de que
    /// choquen las oleadas. Así fue el fallo: «Invasiones 14» en la ruta y
    /// «6 de 13» en las oleadas para la misma partida.
    #[test]
    fn las_invasiones_son_las_de_la_ruta() {
        use serde_json::json;
        let jugador = |team: i32| json!({
            "puuid": "x", "teamId": team, "championName": "Test", "kills": 0, "deaths": 0,
            "assists": 0, "goldEarned": 0, "totalDamageDealtToChampions": 0, "win": false,
            "teamPosition": "JUNGLE"
        });
        let m: MatchDto = serde_json::from_value(json!({
            "info": {"gameDuration": 1800, "participants": [jugador(100), jugador(200)]}
        })).unwrap();
        let tl: TimelineDto = serde_json::from_value(json!({"info": {"frames": [{"timestamp": 0, "events": []}]}})).unwrap();
        let clear = |camp: &str, side: &str, start: f64| json!({"camp": camp, "side": side, "start": start, "end": start + 8.0});
        let ruta: crate::jungle_route::Route = serde_json::from_value(json!({
            "video_offset": 0.0, "game_duration": 1800.0,
            "clears": [
                clear("raptors", "enemy", 60.0),
                clear("blue", "own", 100.0),
                clear("wolves", "enemy", 300.0),
                clear("campamento_nuevo", "enemy", 400.0),
            ],
            "first_clear_camps": 1, "first_clear_end": 108.0, "full_clear": false, "recalls": [],
            "budget": {"farming": 0.0, "moving": 0.0, "lane": 0.0, "base": 0.0, "dead": 0.0, "unknown": 0.0},
            "invades": 3, "scuttles": 0, "mean_delay": null, "delays": 0, "deaths": [],
            "coverage": 0.5, "agreement": 0.3
        })).unwrap();
        let raw = r#"{"frames":[{"t":300,"a":[],"e":[]}]}"#;
        let r = analizar(raw, &tl, &m, 1, 0.0, Some(&ruta), None);
        assert_eq!(r.invades.len(), ruta.invades);
        let v: Vec<(&str, &str)> = r.invades.iter().map(|i| (i.camp.as_str(), i.verdict)).collect();
        assert_eq!(v, [("raptors", "early"), ("wolves", "unknown"), ("campamento_nuevo", "unknown")]);
        assert!(r.invades[2].lanes.is_empty());
        // Sin ruta (no es jungla, o sin rastro), ninguna.
        assert!(analizar(raw, &tl, &m, 1, 0.0, None, None).invades.is_empty());
    }

    /// Valores de `cv2.cvtColor(.., COLOR_BGR2HSV)` (OpenCV 4.13 del runtime
    /// empaquetado), apuntados una vez.
    #[test]
    fn hsv_como_opencv() {
        let casos: [([u8; 3], Hsv); 15] = [
            ([0, 0, 255], [0, 255, 255]),
            ([0, 255, 0], [60, 255, 255]),
            ([255, 0, 0], [120, 255, 255]),
            ([128, 128, 128], [0, 0, 128]),
            ([0, 0, 0], [0, 0, 0]),
            ([255, 255, 255], [0, 0, 255]),
            ([206, 147, 74], [103, 163, 206]),
            ([37, 43, 159], [1, 196, 159]),
            ([45, 53, 205], [2, 199, 205]),
            ([10, 200, 30], [57, 242, 200]),
            ([200, 10, 200], [150, 242, 200]),
            ([1, 2, 3], [15, 170, 3]),
            ([254, 0, 1], [120, 255, 254]),
            ([100, 101, 99], [75, 5, 101]),
            ([0, 128, 255], [15, 255, 255]),
        ];
        for ([b, g, r], hsv) in casos {
            assert_eq!(bgr_a_hsv(b, g, r), hsv, "BGR {b},{g},{r}");
        }
    }

    #[test]
    fn in_range_incluye_los_extremos() {
        assert!(en_rango([100, 120, 140], AZUL));
        assert!(en_rango([112, 235, 255], AZUL));
        assert!(!en_rango([99, 120, 140], AZUL));
        assert!(!en_rango([113, 235, 255], AZUL));
        assert!(!en_rango([100, 119, 140], AZUL));
        assert!(!en_rango([100, 236, 140], AZUL));
        assert!(!en_rango([100, 120, 139], AZUL));
        assert!(en_rango([0, 140, 100], ROJO_1) && en_rango([7, 255, 255], ROJO_1));
        assert!(en_rango([172, 140, 100], ROJO_2) && en_rango([179, 255, 255], ROJO_2));
    }

    fn mascara(filas: &[&str]) -> (Vec<bool>, usize, usize) {
        let w = filas[0].len();
        (filas.iter().flat_map(|f| f.bytes().map(|c| c == b'#')).collect(), w, filas.len())
    }

    #[test]
    fn componentes_con_8_conectividad() {
        let (m, w, h) = mascara(&[
            "....##", //
            "#...##",
            ".#....",
            "..#..#",
        ]);
        let c = componentes(&m, w, h);
        // La diagonal es una sola mancha. Orden de OpenCV: por bloque de 2×2,
        // así que la de (0,1) va antes que la de (4,0) aunque empiece una fila
        // más abajo.
        assert_eq!(
            c,
            [
                Componente { x: 0, y: 1, ancho: 3, alto: 3, area: 3 },
                Componente { x: 4, y: 0, ancho: 2, alto: 2, area: 4 },
                Componente { x: 5, y: 3, ancho: 1, alto: 1, area: 1 },
            ]
        );
        let (vacia, w, h) = mascara(&["...", "..."]);
        assert!(componentes(&vacia, w, h).is_empty());
    }

    #[test]
    fn mide_los_subditos_de_un_fotograma() {
        let (w, h) = (100usize, 60usize);
        let mut fr = vec![0u8; w * h * 3];
        let mut pinta = |x0: usize, y0: usize, bw: usize, bh: usize, bgr: [u8; 3]| {
            for y in y0..y0 + bh {
                for x in x0..x0 + bw {
                    fr[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&bgr);
                }
            }
        };
        let azul = [206, 147, 74];
        let rojo = [37, 43, 159];
        pinta(10, 10, 10, 10, azul); // un súbdito
        pinta(40, 10, 30, 10, azul); // tres en cadena
        pinta(60, 30, 30, 30, azul); // grueso: un icono
        pinta(10, 40, 10, 10, rojo); // un rival
        let (a, e) = detectar(&fr, w, h, 10.0);
        assert_eq!(a, [(15.0, 15.0), (45.0, 15.0), (55.0, 15.0), (65.0, 15.0)]);
        assert_eq!(e, [(15.0, 45.0)]);
        assert_eq!(a_mapa(a[0], w, h), [2230, 11152]);
        // `round` de Python: al par en el empate.
        assert_eq!(a_mapa((50.0, 30.0), w, h), [7435, 7435]);
        assert_eq!(a_mapa((0.5 * 100.0 / MAPA, 60.0), w, h), [0, 0]);
        assert_eq!(a_mapa((1.5 * 100.0 / MAPA, 60.0), w, h), [2, 0]);
    }

    #[test]
    fn lee_el_instante_de_showinfo() {
        let l = b"[Parsed_showinfo_1 @ 0000] n:   3 pts:  12000 pts_time:4.004   duration:  16";
        assert_eq!(pts_time(l), Some(Ok(4.004)));
        assert_eq!(pts_time(b"pts_time: x pts_time:  7.5"), Some(Ok(7.5)));
        assert_eq!(pts_time(b"pts_time:1.2.3"), Some(Err(())));
        assert_eq!(pts_time(b"pts_time:-0.5"), None);
        assert_eq!(redondear_2(4.125), 4.12);
        assert_eq!(redondear_2(12.345), 12.35);
    }

    /// Paridad con OpenCV en los 16,7 M colores. `LR_HSV_OPENCV` es la salida
    /// de `cv2.cvtColor` sobre todos los BGR en orden (b, g, r), 3 bytes cada uno.
    #[test]
    fn hsv_igual_que_opencv_en_todos_los_colores() {
        let Ok(ruta) = std::env::var("LR_HSV_OPENCV") else { return };
        let t = std::fs::read(ruta).unwrap();
        assert_eq!(t.len(), 256 * 256 * 256 * 3);
        for (i, hsv) in t.chunks_exact(3).enumerate() {
            let (b, g, r) = ((i >> 16) as u8, (i >> 8) as u8, i as u8);
            assert_eq!(bgr_a_hsv(b, g, r), [hsv[0], hsv[1], hsv[2]], "BGR {b},{g},{r}");
        }
    }

    /// Paridad con `connectedComponentsWithStats(.., 8)`: `LR_CCL_OPENCV` es un
    /// JSON `[{"w","h","m": "0101…","st": [[x,y,w,h,area]…]}]` sin el fondo.
    #[test]
    fn componentes_igual_que_opencv() {
        let Ok(ruta) = std::env::var("LR_CCL_OPENCV") else { return };
        let casos: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(ruta).unwrap()).unwrap();
        for (n, c) in casos.iter().enumerate() {
            let (w, h) = (c["w"].as_u64().unwrap() as usize, c["h"].as_u64().unwrap() as usize);
            let m: Vec<bool> = c["m"].as_str().unwrap().bytes().map(|b| b == b'1').collect();
            let st: Vec<[i32; 5]> = serde_json::from_value(c["st"].clone()).unwrap();
            let mio: Vec<[i32; 5]> =
                componentes(&m, w, h).iter().map(|c| [c.x, c.y, c.ancho, c.alto, c.area]).collect();
            assert_eq!(mio, st, "caso {n} ({w}x{h})");
        }
        println!("{} máscaras iguales", casos.len());
    }

    /// Lee un vídeo con el lector de Rust, para compararlo con el script:
    /// `LR_OLEADAS_VIDEO`, `LR_OLEADAS_SALIDA`, `LR_OLEADAS_WH` ("2560x1440")
    /// y `LR_FFMPEG`. Usa el recorte fijo.
    #[test]
    fn oleadas_de_un_video() {
        let (Ok(video), Ok(salida), Ok(wh), Ok(ffmpeg)) = (
            std::env::var("LR_OLEADAS_VIDEO"),
            std::env::var("LR_OLEADAS_SALIDA"),
            std::env::var("LR_OLEADAS_WH"),
            std::env::var("LR_FFMPEG"),
        ) else {
            return;
        };
        let (w, h) = wh.split_once('x').unwrap();
        let r = leer_video(
            &ffmpeg,
            &video,
            std::path::Path::new(&salida),
            w.parse().unwrap(),
            h.parse().unwrap(),
            crate::minimap::RECT_FIJO,
        );
        println!("{r:?}");
        assert!(r.is_ok());
    }

    /// `MIS_PARTIDAS_DIR=... cargo test --lib oleadas_en_mis_partidas -- --nocapture`
    #[test]
    fn oleadas_en_mis_partidas() {
        let Ok(dir) = std::env::var("MIS_PARTIDAS_DIR") else { return };
        for d in std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()) {
            let id = d.file_name().unwrap().to_string_lossy().to_string();
            let (Ok(raw), Ok(rm), Ok(rtl), Ok(rmeta)) = (
                std::fs::read_to_string(d.join(FICHERO)),
                std::fs::read_to_string(d.join("riot_match.json")),
                std::fs::read_to_string(d.join("riot_timeline.json")),
                std::fs::read_to_string(d.join(format!("{id}.json"))),
            ) else { continue };
            let m: MatchDto = serde_json::from_str(&rm).unwrap();
            let tl: TimelineDto = serde_json::from_str(&rtl).unwrap();
            let meta: crate::storage::MatchMetadata = serde_json::from_str(&rmeta).unwrap();
            let pid = crate::jugador::participant_id(&meta, &m.info.participants).unwrap();
            // La ruta como la enseña la app: por la carpeta de partidas de la
            // configuración, que en la máquina del usuario es esta misma. Si
            // no lo es, se rehace aquí con `build` (y la comparación de abajo
            // deja de decir nada de la caché).
            let misma_carpeta = std::fs::canonicalize(crate::storage::get_videos_dir()).ok()
                == std::fs::canonicalize(&dir).ok();
            let ruta = if misma_carpeta {
                crate::jungle_route::ruta_de_partida(&id)
            } else {
                std::fs::read_to_string(d.join("minimap_positions.json"))
                    .ok()
                    .and_then(|r| crate::minimap::Positions::from_json(&r))
                    .filter(|p| crate::jungle_route::es_jungla(&m.info.participants, p.self_participant_id))
                    .and_then(|p| crate::jungle_route::build(&tl, &m.info.participants, &p))
            };
            let r = analizar(&raw, &tl, &m, pid, meta.video_offset.unwrap_or(0.0), ruta.as_ref(), None);
            let visto = |i: usize| r.series.iter().filter(|s| s[i] >= 0.0).count() as f64 / r.series.len().max(1) as f64;
            println!(
                "{id} equipo {} · carriles vistos top {:.0}% mid {:.0}% bot {:.0}%",
                m.info.participants[(pid - 1) as usize].teamId, 100.0 * visto(1), 100.0 * visto(2), 100.0 * visto(3)
            );
            if let Some(ruta) = &ruta {
                let prio = r.invades.iter().filter(|i| i.verdict == "prio").count();
                println!(
                    "   ruta: invasiones {} (acuerdo {:.0}%) · oleadas: invasiones con prioridad {prio} de {}",
                    ruta.invades, ruta.agreement * 100.0, r.invades.len()
                );
                assert_eq!(r.invades.len(), ruta.invades, "{id}: las oleadas y la ruta cuentan invasiones distintas");
            }
            for s in r.series.iter().step_by(15) {
                println!("   {:>5.0}s top {:>5.2} mid {:>5.2} bot {:>5.2}", s[0], s[1], s[2], s[3]);
            }
            for i in &r.invades {
                println!("   invasión {:>5.0}s {} {:?} {} muerte {}", i.t_game, i.camp, i.lanes.iter().map(|l| (l.lane, l.push)).collect::<Vec<_>>(), i.verdict, i.died);
            }
            for g in &r.ganks {
                println!("   gank {:>5.0}s {} {:?} {} {}", g.t_game, g.lane, g.push, g.setup, g.outcome);
            }
            for o in &r.objectives {
                println!("   objetivo {:>5.0}s {} nuestro {} {:?} {}", o.t_game, o.kind, o.ours, o.lanes.iter().map(|l| (l.lane, l.push)).collect::<Vec<_>>(), o.verdict);
            }
        }
    }
}
