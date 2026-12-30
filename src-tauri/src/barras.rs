//! Las barras de vida sobre los campeones: dónde está cada uno en pantalla.
//!
//! Las lee [`leer_video`] en ventanas cortas del vídeo y quedan en
//! `barras.json`. Es el port a Rust de `python_scripts/barras.py`, que se
//! queda en el repositorio sólo para comprobar que los dos dan lo mismo.
//! Se usan para dos cosas:
//!
//! - **La línea de fuego** de cada pelea que te empiezan ([`crate::golpes`]):
//!   hacia dónde te movías respecto al rival más cercano cuando te llegó el
//!   primer golpe. Una habilidad lineal se esquiva saliendo de su línea, en
//!   lateral; huir o acercarte por la misma línea es lo que la hace fácil de
//!   acertar. La dirección se mide desde TU campeón en pantalla, no desde el
//!   centro: la cámara del usuario va suelta y el centro no es él.
//! - **La puntería**: en cada pulsación de Q/W/E/R (grabadas desde el
//!   2026-10-07), a quién apuntabas, si apuntaste adonde estaba o adonde iba,
//!   y si perdió vida después. Sin teclas grabadas no hay nada que medir.
//!
//! Todo en píxeles del VÍDEO. Los clics se guardan en píxeles del escritorio y
//! se escalan con `mouse_space_w/h`, asumiendo el juego a pantalla completa
//! (como en todas las grabaciones del usuario).

use std::sync::atomic::{AtomicUsize, Ordering};
use serde::{Deserialize, Serialize};

use crate::cv::{cierre_horizontal_bit, clasificar, componentes, hsv_en, Hsv};
use crate::storage::MatchMetadata;

pub const FICHERO: &str = "barras.json";

/// Por debajo de este ángulo entre tu movimiento y la línea de fuego, te
/// movías por la línea (huyendo o acercándote): 30° es un tercio del giro
/// hasta el lateral puro.
const EN_LINEA_GRADOS: f64 = 30.0;
/// Un rival "apuntado" está a menos de esto de la dirección del cursor.
const OBJETIVO_GRADOS: f64 = 25.0;
/// Dentro de esto, apuntaste a donde estaba.
const DIRECTO_GRADOS: f64 = 3.0;
/// Pérdida de vida del objetivo que cuenta como acierto.
const ACIERTO: f64 = 0.03;

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct Bar {
    pub team: String,
    pub x: f64,
    pub y: f64,
    pub hp: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Frame {
    pub t: f64,
    pub bars: Vec<Bar>,
}

#[derive(Deserialize, Debug)]
pub struct Barras {
    pub width: f64,
    pub height: f64,
    pub frames: Vec<Frame>,
}

impl Barras {
    pub fn from_json(raw: &str) -> Option<Self> {
        let mut b: Self = serde_json::from_str(raw).ok()?;
        b.frames.sort_by(|a, c| a.t.total_cmp(&c.t));
        Some(b)
    }

    pub fn load(match_id: &str) -> Option<Self> {
        Self::from_json(&std::fs::read_to_string(ruta(match_id)).ok()?)
    }

    /// El fotograma leído más cercano a `t`, a menos de `tol` segundos.
    fn en(&self, t: f64, tol: f64) -> Option<&Frame> {
        let i = self.frames.partition_point(|f| f.t < t);
        [i.checked_sub(1), Some(i)]
            .into_iter()
            .flatten()
            .filter_map(|j| self.frames.get(j))
            .filter(|f| (f.t - t).abs() <= tol)
            .min_by(|a, b| (a.t - t).abs().total_cmp(&(b.t - t).abs()))
    }
}

pub fn ruta(match_id: &str) -> std::path::PathBuf {
    crate::storage::get_match_dir(match_id).join(FICHERO)
}

fn yo(f: &Frame) -> Option<&Bar> {
    f.bars.iter().find(|b| b.team == "self")
}

/// Ángulo sin signo entre dos vectores, en grados.
fn angulo(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (na, nb) = (a.0.hypot(a.1), b.0.hypot(b.1));
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    ((a.0 * b.0 + a.1 * b.1) / (na * nb)).clamp(-1.0, 1.0).acos().to_degrees()
}

/// Ángulo con signo de `a` a `b`, en grados (-180..180).
fn angulo_signo(a: (f64, f64), b: (f64, f64)) -> f64 {
    let c = a.0 * b.1 - a.1 * b.0;
    let d = a.0 * b.0 + a.1 * b.1;
    c.atan2(d).to_degrees()
}

/// Escala del escritorio (donde están los clics) al vídeo.
fn escala(b: &Barras, m: &MatchMetadata) -> Option<(f64, f64)> {
    (m.mouse_space_w > 0 && m.mouse_space_h > 0)
        .then(|| (b.width / m.mouse_space_w as f64, b.height / m.mouse_space_h as f64))
}

/// Hacia dónde te movías respecto al rival más cercano en pantalla cuando te
/// llegó el golpe de `tv` (segundos de vídeo): "lateral", "away" (huyendo por
/// su línea), "toward" (hacia él) u "offscreen" (ningún rival en pantalla).
/// `None` si no hay lectura o no diste ninguna orden de movimiento.
pub fn linea_de_fuego(b: &Barras, m: &MatchMetadata, tv: f64) -> Option<&'static str> {
    let f = b.en(tv, 0.25)?;
    let s = yo(f)?;
    let rival = f
        .bars
        .iter()
        .filter(|x| x.team == "enemy")
        .min_by(|a, c| (a.x - s.x).hypot(a.y - s.y).total_cmp(&(c.x - s.x).hypot(c.y - s.y)));
    let Some(e) = rival else { return Some("offscreen") };
    let (sx, sy) = escala(b, m)?;
    let clic = m
        .mouse_events
        .iter()
        .filter(|ev| ev.evt == "right_click" && ev.t <= tv && ev.t >= tv - 1.5)
        .last()?;
    let mov = (clic.x * sx - s.x, clic.y * sy - s.y);
    if mov.0.hypot(mov.1) < 0.02 * b.height {
        return None;
    }
    let fuego = (s.x - e.x, s.y - e.y);
    let a = angulo(mov, fuego);
    Some(if a <= EN_LINEA_GRADOS {
        "away"
    } else if a >= 180.0 - EN_LINEA_GRADOS {
        "toward"
    } else {
        "lateral"
    })
}

/// Ventanas que leer: alrededor de cada apertura de pelea y de cada pulsación
/// de habilidad. Se funden las que se solapan.
pub fn ventanas(aperturas: &[f64], m: &MatchMetadata) -> Vec<[f64; 2]> {
    let mut v: Vec<[f64; 2]> = aperturas.iter().map(|t| [t - 0.6, t + 0.1]).collect();
    v.extend(
        m.mouse_events
            .iter()
            .filter(|e| matches!(e.evt.as_str(), "key_q" | "key_w" | "key_e" | "key_r"))
            .map(|e| [e.t - 0.3, e.t + 1.0]),
    );
    v.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out: Vec<[f64; 2]> = Vec::new();
    for w in v {
        let w = [w[0].max(0.0), w[1]];
        match out.last_mut() {
            Some(u) if w[0] <= u[1] + 0.1 => u[1] = u[1].max(w[1]),
            _ => out.push(w),
        }
    }
    out
}

#[derive(Debug, Clone, Serialize)]
pub struct Tiro {
    pub t_video: f64,
    /// "Q", "W", "E" o "R".
    pub key: String,
    /// "direct" (adonde estaba), "lead" (adonde iba), "behind" (por detrás de
    /// su movimiento) o "still" (el objetivo estaba quieto).
    pub aim: &'static str,
    /// Grados entre donde apuntaste y donde estaba.
    pub offset_deg: f64,
    /// Si perdió vida en el segundo siguiente. `None` si se le perdió de vista.
    pub hit: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct AimReport {
    /// "ok", "no_keys" (partida sin teclas grabadas), "no_bars", "no_match".
    pub status: String,
    pub matches: usize,
    /// Pulsaciones de habilidad con tu campeón en pantalla.
    pub presses: usize,
    /// De ellas, con un rival en la dirección del cursor.
    pub aimed: usize,
    pub by_aim: Vec<AimBucket>,
    pub by_key: Vec<AimBucket>,
    pub list: Vec<Tiro>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct AimBucket {
    pub key: String,
    pub n: usize,
    /// Con acierto conocido.
    pub known: usize,
    pub hits: usize,
}

fn cubo(v: &mut Vec<AimBucket>, key: &str, hit: Option<bool>) {
    let c = match v.iter_mut().position(|c| c.key == key) {
        Some(i) => &mut v[i],
        None => {
            v.push(AimBucket { key: key.to_string(), ..Default::default() });
            v.last_mut().unwrap()
        }
    };
    c.n += 1;
    if let Some(h) = hit {
        c.known += 1;
        c.hits += h as usize;
    }
}

/// El rival de `f` que mejor sigue a `pos` (mismo campeón un instante después).
fn seguir<'a>(f: &'a Frame, pos: (f64, f64), radio: f64) -> Option<&'a Bar> {
    f.bars
        .iter()
        .filter(|b| b.team == "enemy")
        .map(|b| (b, (b.x - pos.0).hypot(b.y - pos.1)))
        .filter(|(_, d)| *d < radio)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(b, _)| b)
}

pub fn punteria(b: &Barras, m: &MatchMetadata) -> AimReport {
    let mut r = AimReport { status: "ok".into(), matches: 1, ..Default::default() };
    let teclas: Vec<_> = m
        .mouse_events
        .iter()
        .filter(|e| matches!(e.evt.as_str(), "key_q" | "key_w" | "key_e" | "key_r"))
        .collect();
    if teclas.is_empty() {
        r.status = "no_keys".into();
        return r;
    }
    let Some((sx, sy)) = escala(b, m) else {
        r.status = "no_keys".into();
        return r;
    };
    let h = b.height;
    for ev in teclas {
        let Some(f0) = b.en(ev.t, 0.12) else { continue };
        let Some(s) = yo(f0) else { continue };
        let apunte = (ev.x * sx - s.x, ev.y * sy - s.y);
        // Sobre ti mismo: no es un tiro (escudos, autolanzadas).
        if apunte.0.hypot(apunte.1) < 0.05 * h {
            continue;
        }
        r.presses += 1;
        let objetivo = f0
            .bars
            .iter()
            .filter(|x| x.team == "enemy")
            .map(|x| (x, angulo(apunte, (x.x - s.x, x.y - s.y))))
            .filter(|(x, a)| *a < OBJETIVO_GRADOS && (x.x - s.x).hypot(x.y - s.y) < 0.6 * h)
            .min_by(|a, c| a.1.total_cmp(&c.1))
            .map(|(x, _)| x);
        let Some(e) = objetivo else { continue };
        r.aimed += 1;

        // Hacia dónde iba: su posición 0,3 s antes, respecto a ti (así se
        // descuenta en parte que la cámara se moviera).
        let rel = (e.x - s.x, e.y - s.y);
        let previo = b.en(ev.t - 0.3, 0.12).and_then(|fp| {
            let sp = yo(fp)?;
            let ep = seguir(fp, (e.x, e.y), 0.12 * h)?;
            Some((ep.x - sp.x, ep.y - sp.y))
        });
        let desvio = angulo_signo(rel, apunte);
        let aim = match previo {
            None => "still",
            Some(p) => {
                let mov = (rel.0 - p.0, rel.1 - p.1);
                // Lo que se mueve de lado respecto a tu línea hacia él.
                let n = rel.0.hypot(rel.1).max(1.0);
                let lateral = (rel.0 * mov.1 - rel.1 * mov.0) / n;
                if lateral.abs() < 0.01 * h {
                    "still"
                } else if desvio.abs() <= DIRECTO_GRADOS {
                    "direct"
                } else if desvio.signum() == lateral.signum() {
                    "lead"
                } else {
                    "behind"
                }
            }
        };

        // ¿Perdió vida en el segundo siguiente?
        let mut pos = (e.x, e.y);
        let mut minimo = e.hp;
        let mut visto = false;
        for f in b.frames.iter().filter(|f| f.t > ev.t && f.t <= ev.t + 1.0) {
            if let Some(x) = seguir(f, pos, 0.12 * h) {
                pos = (x.x, x.y);
                minimo = minimo.min(x.hp);
                visto = true;
            }
        }
        let hit = visto.then_some(e.hp - minimo >= ACIERTO);
        let key = ev.evt.trim_start_matches("key_").to_uppercase();
        cubo(&mut r.by_aim, aim, hit);
        cubo(&mut r.by_key, &key, hit);
        r.list.push(Tiro {
            t_video: ev.t,
            key,
            aim,
            offset_deg: (desvio * 10.0).round() / 10.0,
            hit,
        });
    }
    r
}

// ------------------------------------------------------------ lectura del vídeo
//
// Lo mismo que hacía `python_scripts/barras.py`, paso por paso y con los
// mismos números: mismo ffmpeg por ventana, mismos umbrales y el mismo
// `barras.json`. Las piezas de OpenCV (`cvtColor` a HSV, `inRange`,
// `morphologyEx` y `connectedComponentsWithStats`) son las de [`crate::cv`].

/// Alto del relleno de vida, en fracción del alto del vídeo (13 px en 1440p).
const RELLENO: f64 = 0.009;
/// Largo de la barra entera (127 px en 1440p).
const BARRA: f64 = 0.088;
/// Ancho de la caja del nivel (25 px en 1440p).
const CAJA: f64 = 0.0175;
/// De la barra al centro del campeón (los pies quedan más abajo; el centro
/// del cuerpo es lo que importa para direcciones).
const AL_CUERPO: f64 = 0.075;
/// Fotogramas por segundo que se leen en cada ventana.
const FPS: f64 = 10.0;

/// Colores del relleno (HSV de OpenCV), medidos: tuya (45,180,220) BGR,
/// aliada (202,139,43), rival (27,39,131)-(60,60,200). En este orden salen.
const COLORES: [(&str, (Hsv, Hsv)); 3] = [
    ("self", ([18, 150, 150], [30, 255, 255])),
    ("ally", ([96, 150, 140], [106, 255, 255])),
    ("enemy", ([0, 140, 90], [7, 255, 255])),
];

/// Los índices de un corte `[a:b]` de Python sobre `n` elementos: los
/// negativos cuentan desde el final y todo se recorta a `0..n`.
fn corte(a: i64, b: i64, n: usize) -> std::ops::Range<usize> {
    let n = n as i64;
    let ajusta = |i: i64| if i < 0 { (i + n).max(0) } else { i.min(n) };
    let (a, b) = (ajusta(a), ajusta(b));
    a as usize..b.max(a) as usize
}

/// `round(v, d)` de Python sobre un `float`: redondeo decimal exacto, al par
/// en el empate. El formateo de Rust con precisión hace lo mismo.
fn redondear(v: f64, d: usize) -> f64 {
    format!("{v:.d$}").parse().unwrap_or(v)
}

/// `round(v, 3)` de NumPy sobre un `np.float64`: `rint(v * 1000) / 1000`, que
/// no siempre coincide con el de Python (0,0005 da 0,0 y no 0,001).
fn redondear_np_3(v: f64) -> f64 {
    (v * 1000.0).round_ties_even() / 1000.0
}

/// `(cumple(p)).mean(axis=1).max()` sobre `hsv[filas, cols]`: la mejor fila.
/// 0 si el trozo está vacío. `fr` es el fotograma BGR: el HSV se saca sólo de
/// los píxeles que se miran.
fn mejor_fila(
    fr: &[u8],
    w: usize,
    filas: std::ops::Range<usize>,
    cols: std::ops::Range<usize>,
    cumple: impl Fn(Hsv) -> bool,
) -> f64 {
    if filas.is_empty() || cols.is_empty() {
        return 0.0;
    }
    let n = cols.len() as f64;
    filas
        .map(|y| cols.clone().filter(|x| cumple(hsv_en(fr, y * w + x))).count() as f64 / n)
        .fold(f64::NEG_INFINITY, f64::max)
}

/// `np.median` de los V de `hsv[filas, cols]` (no vacío): con un número par
/// de valores, la media de los dos centrales. `fr` es el fotograma BGR.
fn mediana_v(fr: &[u8], w: usize, filas: std::ops::Range<usize>, cols: std::ops::Range<usize>) -> f64 {
    let mut cuenta = [0usize; 256];
    let mut n = 0;
    for y in filas {
        for x in cols.clone() {
            cuenta[hsv_en(fr, y * w + x)[2] as usize] += 1;
            n += 1;
        }
    }
    // El valor en la posición `k` de los ordenados.
    let en = |k: usize| {
        let mut acum = 0;
        for (v, c) in cuenta.iter().enumerate() {
            acum += c;
            if acum > k {
                return v as f64;
            }
        }
        255.0
    };
    if n % 2 == 1 {
        en(n / 2)
    } else {
        (en(n / 2 - 1) + en(n / 2)) / 2.0
    }
}

/// Las barras de campeón de un fotograma BGR `w × h`, ya sin duplicados.
/// `x, y`: centro aproximado del campeón en píxeles del vídeo. `hp`: 0..1.
///
/// El script pasaba el fotograma entero a HSV; aquí sólo se clasifica cada
/// píxel por los tres colores, y el HSV de las cajas y marcos se saca de los
/// pocos píxeles que se miran. Da lo mismo y es mucho menos trabajo.
fn barras_de(fr: &[u8], w: usize, h: usize) -> Vec<Bar> {
    let hf = h as f64;
    let alto = RELLENO * hf;
    let largo = BARRA * hf;
    let clases = clasificar(&fr[..w * h * 3], &COLORES.map(|(_, r)| r));
    // Cada color va por su cuenta, en su hilo; se juntan en el orden de `COLORES`.
    let mut out: Vec<Bar> = std::thread::scope(|s| {
        let hilos: Vec<_> = (0..COLORES.len())
            .map(|i| {
                let clases = &clases;
                s.spawn(move || barras_de_color(fr, clases, i, w, h))
            })
            .collect();
        hilos.into_iter().flat_map(|hilo| hilo.join().expect("hilo de barras")).collect()
    });
    // Un mismo campeón no puede dar dos barras: si dos caen encima, la más larga.
    out.sort_by(|a, b| b.hp.total_cmp(&a.hp));
    let mut finales: Vec<Bar> = Vec::new();
    for b in out {
        if finales.iter().all(|o| (b.x - o.x).abs() > 0.3 * largo || (b.y - o.y).abs() > 2.0 * alto) {
            finales.push(b);
        }
    }
    finales
}

/// Las barras del color `COLORES[i]` de un fotograma BGR, con duplicados.
/// `clases` es la salida de [`clasificar`] con los rangos de `COLORES`.
fn barras_de_color(fr: &[u8], clases: &[u8], i: usize, w: usize, h: usize) -> Vec<Bar> {
    let team = COLORES[i].0;
    let hf = h as f64;
    let alto = RELLENO * hf;
    let largo = BARRA * hf;
    let caja = CAJA * hf;
    // Las marcas negras de cada 100 de vida parten el relleno: se cierran.
    let k = ((alto * 0.35) as i64).max(3) as usize;
    let mut out: Vec<Bar> = Vec::new();
    let m = cierre_horizontal_bit(clases, 1 << i, w, h, k);
    for c in componentes(&m, w, h) {
        let (x, y, cw, ch) = (c.x as i64, c.y as i64, c.ancho as i64, c.alto as i64);
        let (cwf, chf) = (cw as f64, ch as f64);
        if !(0.55 * alto <= chf && chf <= 1.35 * alto) || cwf > 1.08 * largo || (c.area as f64) < 0.5 * cwf * chf {
            continue;
        }
        // La caja del nivel: oscura, con el número en blanco, justo a la izquierda.
        let cx0 = (x as f64 - caja - 0.004 * hf) as i64;
        let cx1 = (x as f64 - 0.002 * hf) as i64;
        let cy0 = (y as f64 - 0.003 * hf) as i64;
        let cy1 = ((y + ch) as f64 + 0.004 * hf) as i64;
        if cx0 < 0 || cy0 < 0 || cy1 > h as i64 {
            continue;
        }
        let (fy, fx) = (corte(cy0, cy1, h), corte(cx0, cx1, w));
        if fy.is_empty() || fx.is_empty() {
            continue;
        }
        let n = (fy.len() * fx.len()) as f64;
        let (mut blancos, mut suma_v) = (0usize, 0u64);
        for yy in fy {
            for p in fx.clone().map(|xx| hsv_en(fr, yy * w + xx)) {
                blancos += (p[2] > 190 && p[1] < 70) as usize;
                suma_v += p[2] as u64;
            }
        }
        let blanco = blancos as f64 / n;
        // Un "1" son pocos píxeles blancos: el mínimo es bajo a propósito.
        if !(0.015..=0.45).contains(&blanco) || suma_v as f64 / n > 140.0 {
            continue;
        }
        // El marco gris que rodea la barra entera, encima del relleno y
        // entre la vida y el recurso. El texto azul del chat y la barra de
        // maná del HUD pasaban todo lo anterior y no tienen marco.
        // Medido en 1440p: una fila negra pegada al relleno y, tras ella,
        // dos de gris (S < 30, V ~80-110). Se busca la mejor fila de gris
        // por encima y por debajo, a menos de 0,004 del alto.
        let x1 = (w as i64).min((x as f64 + largo) as i64);
        let margen = ((0.004 * hf).round_ties_even() as i64).max(3);
        let cols = corte(x, x1, w);
        let gris = |p: Hsv| p[1] < 90 && p[2] > 25 && p[2] < 150;
        // En 1080p no queda fila gris entre la vida y el recurso: lo que
        // hay debajo es la barra de maná/energía, de color lleno (o su
        // parte vacía, negra).
        let recurso = |p: Hsv| (p[1] > 100 && p[2] > 80) || p[2] < 40;
        let arriba = mejor_fila(fr, w, corte((y - margen).max(0), y, h), cols.clone(), gris);
        let debajo = corte(y + ch, y + ch + margen + 2, h);
        let abajo = mejor_fila(fr, w, debajo.clone(), cols.clone(), gris)
            .max(0.8 * mejor_fila(fr, w, debajo, cols, recurso));
        if arriba.min(abajo) < 0.5 {
            continue;
        }
        // Lo que falta de vida es negro. El indicador azul de cada clic de
        // movimiento pasaba como una barra aliada casi vacía, con suelo a
        // la derecha en vez de barra vacía.
        if cwf < 0.85 * largo {
            let (fy, fx) = (corte(y + 2, y + ch - 2, h), corte(x + cw + 2, x1, w));
            if !fy.is_empty() && !fx.is_empty() && mediana_v(fr, w, fy, fx) > 60.0 {
                continue;
            }
        }
        // El borde derecho del relleno, en esa franja, da la vida: la
        // última columna cuya media de la máscara (0/255) pasa de 127.
        let (fy, fx) = (corte(y, y + ch, h), corte(x, (x as f64 + largo) as i64, w));
        let filas = fy.len() as f64;
        let ultima = fx.clone().rev().find(|&xx| {
            (fy.clone().filter(|&yy| m[yy * w + xx]).count() * 255) as f64 / filas > 127.0
        });
        let hp = match ultima {
            Some(xx) => {
                let v = (xx - fx.start + 1) as f64 / largo;
                if v < 1.0 {
                    redondear_np_3(v)
                } else {
                    1.0
                }
            }
            None => 0.0,
        };
        out.push(Bar {
            team: team.to_string(),
            x: redondear(x as f64 + largo / 2.0, 1),
            y: redondear(y as f64 + AL_CUERPO * hf, 1),
            hp,
        });
    }
    out
}

/// Las claves en el orden en que las escribía el script.
#[derive(Serialize)]
struct BarrasJson {
    v: u32,
    width: i64,
    height: i64,
    frames: Vec<Frame>,
}

#[derive(Debug)]
pub(crate) enum FalloLectura {
    /// No se pudo lanzar ffmpeg.
    Lanzar(std::io::Error),
    /// Falló la lectura de los fotogramas o no se pudo escribir el resultado.
    Leer(String),
    /// Se pidió parar: no se escribe nada.
    Parada,
}

/// Ventanas que se leen a la vez.
const A_LA_VEZ: usize = 4;

/// Lee las barras de un vídeo `ancho × alto` en las `ventanas` (segundos de
/// vídeo) y las deja en `salida`. Cada ventana es un ffmpeg con `-ss`; si uno
/// falla, esa ventana no da fotogramas y se sigue, como en el script.
/// Devuelve fotogramas leídos y barras en total.
pub(crate) fn leer_video(
    ffmpeg: &str,
    video: &str,
    ventanas: &[[f64; 2]],
    salida: &std::path::Path,
    ancho: i64,
    alto: i64,
    parar: &(dyn Fn() -> bool + Sync),
) -> Result<(usize, usize), FalloLectura> {
    if ancho <= 0 || alto <= 0 {
        return Err(FalloLectura::Leer(format!("tamaño vacío ({ancho}x{alto})")));
    }
    let (w, h) = (ancho as usize, alto as usize);
    // Fotogramas enteros, pero sólo se bajan de la gráfica los elegidos.
    let d = crate::frames::Descodificacion::de(ffmpeg, video);
    let filtro = d.filtro(Some(&format!("fps={FPS:?}")), crate::frames::Bajada::ComoCpu, None).unwrap_or_default();
    let leer_ventana = |[t0, t1]: [f64; 2], buf: &mut Vec<u8>| -> Result<Vec<Frame>, FalloLectura> {
        // `max(0.0, t0)` y `max(0.05, t1 - t0)` de Python: el primero si el
        // segundo no es mayor.
        let desde = if t0 > 0.0 { t0 } else { 0.0 };
        let dur = if t1 - t0 > 0.05 { t1 - t0 } else { 0.05 };
        let (ss, t) = (format!("{desde:.3}"), format!("{dur:.3}"));
        let entrada = [d.entrada(), &["-ss", &ss]].concat();
        let peticion = crate::frames::Peticion {
            video,
            loglevel: "error",
            entrada: &entrada,
            filtro: None,
            salida: &["-t", &t, "-vf", &filtro],
            pixel: crate::frames::Pixel::Bgr24,
            ancho: w,
            alto: h,
        };
        let mut lector = crate::frames::Lector::lanzar(ffmpeg, &peticion, |_| {}).map_err(FalloLectura::Lanzar)?;
        let mut leidos = Vec::new();
        loop {
            // Al volver, `lector` se suelta y cierra su ffmpeg.
            if parar() {
                return Err(FalloLectura::Parada);
            }
            match lector.siguiente(buf) {
                Ok(true) => {}
                Ok(false) => break,
                Err(e) => return Err(FalloLectura::Leer(format!("leyendo fotogramas: {e}"))),
            }
            leidos.push(Frame { t: redondear(desde + leidos.len() as f64 / FPS, 3), bars: barras_de(buf, w, h) });
        }
        // Como el script, que no miraba el código de salida: lo leído vale.
        if let Err(e) = lector.terminar() {
            log::debug!("barras: esperando a ffmpeg: {e}");
        }
        Ok(leidos)
    };

    // Son cientos de ventanas cortas, y en cada una se va más tiempo en
    // arrancar ffmpeg y saltar que en leer: varias a la vez, y luego en orden.
    let siguiente = AtomicUsize::new(0);
    let mut partes = std::thread::scope(|s| {
        let hilos: Vec<_> = (0..A_LA_VEZ.min(ventanas.len()))
            .map(|_| {
                s.spawn(|| {
                    let (mut suyas, mut buf) = (Vec::new(), Vec::new());
                    loop {
                        let i = siguiente.fetch_add(1, Ordering::Relaxed);
                        let Some(v) = ventanas.get(i) else { return Ok(suyas) };
                        match leer_ventana(*v, &mut buf) {
                            Ok(f) => suyas.push((i, f)),
                            Err(e) => {
                                // Con una rota no hay resultado: que las demás no sigan.
                                siguiente.store(ventanas.len(), Ordering::Relaxed);
                                return Err(e);
                            }
                        }
                    }
                })
            })
            .collect();
        let mut partes = Vec::new();
        for h in hilos {
            partes.extend(h.join().map_err(|_| FalloLectura::Leer("la lectura se rompió".into()))??);
        }
        Ok(partes)
    })?;
    partes.sort_unstable_by_key(|(i, _)| *i);
    let frames: Vec<Frame> = partes.into_iter().flat_map(|(_, f)| f).collect();
    let n = frames.len();
    let n_barras = frames.iter().map(|f| f.bars.len()).sum();
    let json = BarrasJson { v: 1, width: ancho, height: alto, frames };
    let texto = serde_json::to_string(&json).map_err(|e| FalloLectura::Leer(e.to_string()))?;
    let mut tmp = salida.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    std::fs::write(&tmp, texto).map_err(|e| FalloLectura::Leer(format!("escribiendo {}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, salida).map_err(|e| FalloLectura::Leer(format!("escribiendo {}: {e}", salida.display())))?;
    Ok((n, n_barras))
}

/// ¿Se pueden leer las barras y aún no se ha hecho? Necesita el HUD leído:
/// las ventanas salen de las peleas que te empezaron.
pub fn falta(_app: &tauri::AppHandle, match_id: &str) -> bool {
    !ruta(match_id).exists()
        && crate::hud::ruta(match_id).exists()
        && crate::storage::get_match_metadata(match_id)
            .map(|m| std::path::Path::new(&m.video_path).exists())
            .unwrap_or(false)
}

/// Lee las barras en las ventanas de una partida. Bloquea (cerca de un minuto),
/// salvo que `parar` diga que se deje.
pub fn procesar(app: &tauri::AppHandle, match_id: &str, parar: &(dyn Fn() -> bool + Sync)) -> Result<(), String> {
    if ruta(match_id).exists() {
        return Ok(());
    }
    let meta = crate::storage::get_match_metadata_con_estela(match_id).map_err(|_| "No se encuentra la partida.")?;
    let aperturas = crate::golpes::aperturas(match_id);
    let v = ventanas(&aperturas, &meta);
    let ffmpeg = crate::proc::ffmpeg(app);
    let (w, h, _) = crate::proc::video_info(&ffmpeg, &meta.video_path).unwrap_or((1920.0, 1080.0, None));
    match leer_video(&ffmpeg, &meta.video_path, &v, &ruta(match_id), w as i64, h as i64, parar) {
        Ok((n, n_barras)) => {
            log::info!("barras: {match_id}: {n} fotogramas en {} ventanas, {n_barras} barras", v.len());
            Ok(())
        }
        Err(FalloLectura::Parada) => Err("Parada.".into()),
        Err(FalloLectura::Leer(e)) => {
            log::warn!("barras: falló {match_id}: {e}");
            Err("No se pudieron leer las barras de vida.".into())
        }
        Err(FalloLectura::Lanzar(e)) => Err(format!("No se pudo lanzar el lector de barras: {e}")),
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

/// La puntería de una partida.
#[tauri::command]
pub async fn get_aim(match_id: String) -> AimReport {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_aim");
    tokio::task::spawn_blocking(move || {
        let Ok(meta) = crate::storage::get_match_metadata_con_estela(&match_id) else {
            return AimReport { status: "no_match".into(), ..Default::default() };
        };
        if !meta.mouse_events.iter().any(|e| e.evt.starts_with("key_")) {
            return AimReport { status: "no_keys".into(), ..Default::default() };
        }
        match Barras::load(&match_id) {
            Some(b) => punteria(&b, &meta),
            None => AimReport { status: "no_bars".into(), ..Default::default() },
        }
    })
    .await
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MouseEventData;

    fn meta(evs: Vec<(f64, f64, f64, &str)>) -> MatchMetadata {
        MatchMetadata {
            mouse_space_w: 1000,
            mouse_space_h: 1000,
            mouse_events: evs.into_iter().map(|(t, x, y, e)| MouseEventData { t, x, y, evt: e.into() }).collect(),
            ..Default::default()
        }
    }

    fn bar(team: &str, x: f64, y: f64, hp: f64) -> Bar {
        Bar { team: team.into(), x, y, hp }
    }

    fn barras(frames: Vec<(f64, Vec<Bar>)>) -> Barras {
        Barras { width: 1000.0, height: 1000.0, frames: frames.into_iter().map(|(t, bars)| Frame { t, bars }).collect() }
    }

    #[test]
    fn linea_de_fuego_lateral_y_huyendo() {
        // Tú en (500,500), el rival a la derecha en (800,500).
        let b = barras(vec![(10.0, vec![bar("self", 500.0, 500.0, 1.0), bar("enemy", 800.0, 500.0, 1.0)])]);
        // Clic hacia arriba: lateral.
        assert_eq!(linea_de_fuego(&b, &meta(vec![(9.5, 500.0, 200.0, "right_click")]), 10.0), Some("lateral"));
        // Clic a la izquierda: huyendo por su línea.
        assert_eq!(linea_de_fuego(&b, &meta(vec![(9.5, 200.0, 510.0, "right_click")]), 10.0), Some("away"));
        // Clic hacia él.
        assert_eq!(linea_de_fuego(&b, &meta(vec![(9.5, 700.0, 500.0, "right_click")]), 10.0), Some("toward"));
        // Sin rival en pantalla.
        let solo = barras(vec![(10.0, vec![bar("self", 500.0, 500.0, 1.0)])]);
        assert_eq!(linea_de_fuego(&solo, &meta(vec![(9.5, 500.0, 200.0, "right_click")]), 10.0), Some("offscreen"));
    }

    #[test]
    fn punteria_adelantada_y_acierto() {
        // El rival a la derecha, bajando por la pantalla (de y=450 a y=500 en 0,3 s).
        // Apuntas por debajo de él (adonde va) y pierde un 10 % de vida.
        let b = barras(vec![
            (9.7, vec![bar("self", 500.0, 500.0, 1.0), bar("enemy", 800.0, 450.0, 0.8)]),
            (10.0, vec![bar("self", 500.0, 500.0, 1.0), bar("enemy", 800.0, 500.0, 0.8)]),
            (10.5, vec![bar("self", 500.0, 500.0, 1.0), bar("enemy", 800.0, 560.0, 0.7)]),
        ]);
        let r = punteria(&b, &meta(vec![(10.0, 800.0, 560.0, "key_r")]));
        assert_eq!(r.aimed, 1);
        assert_eq!(r.list[0].aim, "lead");
        assert_eq!(r.list[0].hit, Some(true));
        // Apuntando por detrás de su movimiento.
        let r = punteria(&b, &meta(vec![(10.0, 800.0, 440.0, "key_q")]));
        assert_eq!(r.list[0].aim, "behind");
    }

    /// Escribe `barras_ventanas.json` en cada partida con el HUD leído, para
    /// lanzar `barras.py` a mano: `BARRAS_VENTANAS=1 cargo test --lib ventanas_de_mis_partidas`
    #[test]
    fn ventanas_de_mis_partidas() {
        if std::env::var("BARRAS_VENTANAS").is_err() {
            return;
        }
        for m in crate::storage::load_all_matches() {
            if !crate::hud::ruta(&m.id).exists() {
                continue;
            }
            let Ok(meta) = crate::storage::get_match_metadata_con_estela(&m.id) else { continue };
            let v = ventanas(&crate::golpes::aperturas(&m.id), &meta);
            let f = crate::storage::get_match_dir(&m.id).join("barras_ventanas.json");
            std::fs::write(&f, serde_json::to_string(&v).unwrap()).unwrap();
            println!("{} {} ventanas", m.id, v.len());
        }
    }

    #[test]
    fn cortes_como_python() {
        assert_eq!(corte(2, 5, 10), 2..5);
        assert_eq!(corte(8, 15, 10), 8..10);
        assert_eq!(corte(5, 3, 10), 5..5);
        // Un final negativo cuenta desde el final, como `a[2:-1]`.
        assert_eq!(corte(2, -1, 10), 2..9);
        assert_eq!(corte(-20, 3, 10), 0..3);
    }

    #[test]
    fn redondeos_de_python_y_de_numpy() {
        // `round` de Python: decimal exacto, al par en el empate.
        assert_eq!(redondear(100.25, 1), 100.2);
        assert_eq!(redondear(147.52, 1), 147.5);
        assert_eq!(redondear(0.1 + 0.2, 3), 0.3);
        // `round` de NumPy: `rint(v * 1000) / 1000`.
        assert_eq!(redondear_np_3(0.0005), 0.0);
        assert_eq!(redondear_np_3(0.0025), 0.002);
        assert_eq!(redondear_np_3(0.0055), 0.006);
        assert_eq!(redondear(0.0055, 3), 0.005);
    }

    #[test]
    fn mediana_como_numpy() {
        // Grises: su V es el propio valor.
        let fr: Vec<u8> = [10u8, 70, 50, 200].iter().flat_map(|v| [*v; 3]).collect();
        assert_eq!(mediana_v(&fr, 4, 0..1, 0..4), 60.0);
        assert_eq!(mediana_v(&fr, 4, 0..1, 0..3), 50.0);
    }

    /// Un fotograma 400×1080 con tu barra: relleno amarillo con una marca negra
    /// de las de cada 100 de vida, la parte vacía en negro, el marco gris y la
    /// caja del nivel con su número. Al lado, una aliada igual pero sin marco.
    #[test]
    fn lee_una_barra_de_un_fotograma() {
        let (w, h) = (400usize, 1080usize);
        let mut fr = vec![0u8; w * h * 3];
        let mut pinta = |x0: usize, y0: usize, bw: usize, bh: usize, bgr: [u8; 3]| {
            for y in y0..y0 + bh {
                for x in x0..x0 + bw {
                    fr[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&bgr);
                }
            }
        };
        // Fondo de suelo, ni negro ni gris.
        pinta(0, 0, w, h, [40, 90, 60]);
        // Tuya en (100, 500), 60 de 95 px llenos.
        pinta(100, 496, 100, 4, [100, 100, 100]);
        pinta(100, 510, 100, 6, [100, 100, 100]);
        pinta(100, 500, 100, 10, [0, 0, 0]);
        pinta(100, 500, 60, 10, [45, 180, 220]);
        pinta(130, 500, 1, 10, [0, 0, 0]);
        pinta(76, 496, 24, 18, [20, 20, 20]);
        pinta(85, 500, 3, 8, [255, 255, 255]);
        // Aliada en (100, 800) sin marco ni caja: no pasa.
        pinta(100, 800, 60, 10, [202, 139, 43]);
        let b = barras_de(&fr, w, h);
        // x = 100 + 95,04/2; y = 500 + 0,075·1080; hp = 60/95,04.
        assert_eq!(b, [bar("self", 147.5, 581.0, 0.631)]);
    }

    /// Lee un vídeo con el lector de Rust, para compararlo con el script:
    /// `LR_BARRAS_VIDEO`, `LR_BARRAS_VENTANAS` (el JSON `[[t0, t1], …]`),
    /// `LR_BARRAS_SALIDA`, `LR_BARRAS_WH` ("2560x1440") y `LR_FFMPEG`.
    #[test]
    fn barras_de_un_video() {
        let (Ok(video), Ok(ventanas), Ok(salida), Ok(wh), Ok(ffmpeg)) = (
            std::env::var("LR_BARRAS_VIDEO"),
            std::env::var("LR_BARRAS_VENTANAS"),
            std::env::var("LR_BARRAS_SALIDA"),
            std::env::var("LR_BARRAS_WH"),
            std::env::var("LR_FFMPEG"),
        ) else {
            return;
        };
        let v: Vec<[f64; 2]> = serde_json::from_str(&std::fs::read_to_string(ventanas).unwrap()).unwrap();
        let (w, h) = wh.split_once('x').unwrap();
        let r = leer_video(&ffmpeg, &video, &v, std::path::Path::new(&salida), w.parse().unwrap(), h.parse().unwrap(), &|| false);
        println!("{r:?}");
        assert!(r.is_ok());

        // Parar a medias (empieza una partida) no deja fichero.
        let otra = std::path::PathBuf::from(format!("{salida}.parada"));
        let vistos = AtomicUsize::new(0);
        let parar = || vistos.fetch_add(1, Ordering::Relaxed) > 20;
        let r = leer_video(&ffmpeg, &video, &v, &otra, w.parse().unwrap(), h.parse().unwrap(), &parar);
        assert!(matches!(r, Err(FalloLectura::Parada)) && !otra.exists());
    }

    #[test]
    fn ventanas_se_funden() {
        let m = meta(vec![(10.0, 0.0, 0.0, "key_q"), (10.5, 0.0, 0.0, "key_w"), (30.0, 0.0, 0.0, "key_d")]);
        let v = ventanas(&[20.0], &m);
        assert_eq!(v.len(), 2);
        assert!((v[0][0] - 9.7).abs() < 1e-9 && (v[0][1] - 11.5).abs() < 1e-9);
    }
}
