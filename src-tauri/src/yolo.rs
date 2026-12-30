//! El detector de cursor de `python_scripts/yolo_backend.py`
//! (`YoloCursorDetector`) en Rust: la etapa del modelo, tal como la corre la
//! app en CPU (`VOD_EP=cpu`, `VOD_RECT=1`, `imgsz` 960, `conf` 0,30).
//!
//! - Entrada: cada fotograma BGR se reduce con `INTER_LINEAR` conservando la
//!   proporción ([`crate::cv::resize_lineal`]) y se centra en un lienzo gris
//!   114 de `tw × th` (`_letterbox`); luego `cv2.dnn.blobFromImage(..,
//!   1/255, swapRB=True)`: RGB en planos, cada byte por `(1/255) as f32`
//!   (multiplicar, no dividir: así lo hace OpenCV y no da lo mismo).
//! - Salida (YOLOv8, `(lote, 4 + clases, anclas)`): clase con más
//!   puntuación (la primera si empatan), fuera las que no pasan de `conf`,
//!   caja deshecha al vídeo en `float` como numpy 2 y NMS como
//!   `cv2.dnn.NMSBoxes` (`Rect2d`, IoU 0,5).
//!
//! Solo modelos `float32` (el script también admitía `float16`; la app usa
//! `cursor_multi_fp32.onnx`). Paridad con el script: `tests::deteccion_igual_que_python`.
//!
//! [`analizar`] es el resto del script (`YoloVideoAnalyzer.run`): lee el vídeo
//! a `VOD_TARGET_FPS`, detecta el cursor por lotes, deja un evento `move` en
//! su punta y busca el clic (el indicador de colores que aparece de golpe
//! junto a la punta) con los mismos ajustes `VOD_*`. Paridad con el script
//! entero: `tests::analisis_igual_que_python`.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::collections::VecDeque;
use std::path::Path;

use crate::onnx::{Modelo, Tensor};

/// Umbral de IoU del NMS (`cv2.dnn.NMSBoxes(.., conf, 0.5)`).
const IOU_MAX: f32 = 0.5;

/// Gris del relleno del lienzo.
const GRIS: u8 = 114;

/// Dónde quedó un fotograma dentro del lienzo: escala y desplazamiento
/// (`r, (dw, dh)` de `_letterbox`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Meta {
    pub r: f64,
    pub dw: usize,
    pub dh: usize,
}

/// Una detección en píxeles del vídeo: centro, tamaño, confianza y clase
/// (la tupla `(cx, cy, bw, bh, score, cls)` del script).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Deteccion {
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
    pub score: f32,
    pub clase: usize,
}

pub(crate) struct Detector {
    /// En la gráfica, el lote entero de una vez. `None`: por el procesador.
    gpu: Option<Modelo>,
    /// Por el procesador, el mismo modelo en varias sesiones que se reparten
    /// cada lote. Vacío mientras vaya la gráfica.
    modelos: Vec<Modelo>,
    ruta: std::path::PathBuf,
    imgsz: usize,
    conf: f32,
    /// Lienzo (ancho, alto): cuadrado hasta [`Detector::fijar_tamano`].
    tw: usize,
    th: usize,
}

/// El lienzo rectangular de `set_frame_size` con `VOD_RECT=1`: ancho `imgsz`
/// y el alto proporcional redondeado (al par, como `round`) a múltiplo de 32.
fn lienzo_rect(imgsz: usize, w: usize, h: usize) -> (usize, usize) {
    let filas = (imgsz as f64 * h as f64 / w as f64 / 32.0).round_ties_even() as usize;
    (imgsz, (filas * 32).max(32))
}

/// `_letterbox`: escala y desplazamiento de un fotograma `w × h` en `tw × th`.
fn meta_de(w: usize, h: usize, tw: usize, th: usize) -> (Meta, usize, usize) {
    let r = (th as f64 / h as f64).min(tw as f64 / w as f64);
    let nw = (w as f64 * r).round_ties_even() as usize;
    let nh = (h as f64 * r).round_ties_even() as usize;
    (Meta { r, dw: tw.saturating_sub(nw) / 2, dh: th.saturating_sub(nh) / 2 }, nw, nh)
}

/// `byte · (1/255 as f32)`, lo que da `blobFromImage` para cada byte.
fn tabla_255() -> [f32; 256] {
    let k = (1.0f64 / 255.0) as f32;
    std::array::from_fn(|v| v as f32 * k)
}

/// `preprocess_one`: el fotograma BGR `w × h` en `out` (`3 × th × tw`).
fn preparar_uno(fr: &[u8], w: usize, h: usize, tw: usize, th: usize, out: &mut [f32]) -> Meta {
    let (meta, nw, nh) = meta_de(w, h, tw, th);
    let r = crate::cv::resize_lineal(fr, w, h, 3, nw, nh);
    let t = tabla_255();
    let plano = tw * th;
    let gris = t[GRIS as usize];
    for y in 0..th {
        let fila_dentro = y >= meta.dh && y < meta.dh + nh;
        for x in 0..tw {
            let i = y * tw + x;
            if fila_dentro && x >= meta.dw && x < meta.dw + nw {
                let s = 3 * ((y - meta.dh) * nw + (x - meta.dw));
                out[i] = t[r[s + 2] as usize];
                out[plano + i] = t[r[s + 1] as usize];
                out[2 * plano + i] = t[r[s] as usize];
            } else {
                out[i] = gris;
                out[plano + i] = gris;
                out[2 * plano + i] = gris;
            }
        }
    }
    meta
}

/// `_preprocess`: el lote `(n, 3, th, tw)` de fotogramas BGR `w × h`, un
/// hilo por fotograma.
fn preparar_lote(frames: &[&[u8]], w: usize, h: usize, tw: usize, th: usize) -> (Vec<f32>, Vec<Meta>) {
    let mut lote = vec![0f32; frames.len() * 3 * tw * th];
    let metas = std::thread::scope(|s| {
        let hilos: Vec<_> = frames
            .iter()
            .zip(lote.chunks_mut(3 * tw * th))
            .map(|(fr, out)| s.spawn(move || preparar_uno(fr, w, h, tw, th, out)))
            .collect();
        hilos.into_iter().map(|t| t.join().expect("preparar_uno")).collect()
    });
    (lote, metas)
}

/// `cv::Rect2d` (x, y, ancho, alto).
type Rect = [f64; 4];

/// `(a & b).area()` de OpenCV para `Rect_<double>`.
fn area_comun(a: &Rect, b: &Rect) -> f64 {
    if a[2] <= 0.0 || a[3] <= 0.0 || b[2] <= 0.0 || b[3] <= 0.0 {
        return 0.0;
    }
    let (xmin, xmax) = if a[0] < b[0] { (a, b) } else { (b, a) };
    let (ymin, ymax) = if a[1] < b[1] { (a, b) } else { (b, a) };
    if (xmin[0] < 0.0 && xmin[0] + xmin[2] < xmax[0])
        || (xmin[0] >= 0.0 && xmin[2] < xmax[0] - xmin[0])
        || (ymin[1] < 0.0 && ymin[1] + ymin[3] < ymax[1])
        || (ymin[1] >= 0.0 && ymin[3] < ymax[1] - ymin[1])
    {
        return 0.0;
    }
    let ancho = (xmin[2] - (xmax[0] - xmin[0])).min(xmax[2]);
    let alto = (ymin[3] - (ymax[1] - ymin[1])).min(ymax[3]);
    ancho * alto
}

/// `rectOverlap`: `1 - jaccardDistance` en `float`.
fn solape(a: &Rect, b: &Rect) -> f32 {
    let (aa, ab) = (a[2] * a[3], b[2] * b[3]);
    let distancia = if aa + ab <= f64::EPSILON {
        0.0
    } else {
        let c = area_comun(a, b);
        1.0 - c / (aa + ab - c)
    };
    1.0 - distancia as f32
}

/// `cv2.dnn.NMSBoxes(cajas, puntos, umbral, IOU_MAX)`: índices guardados, de
/// mayor a menor puntuación; con puntuaciones iguales, el índice menor antes
/// (`stable_sort`).
fn nms(cajas: &[Rect], puntos: &[f32], umbral: f32) -> Vec<usize> {
    let mut orden: Vec<usize> = (0..cajas.len()).filter(|&i| puntos[i] > umbral).collect();
    orden.sort_by(|&a, &b| puntos[b].total_cmp(&puntos[a]));
    let mut guardados: Vec<usize> = Vec::new();
    for i in orden {
        if guardados.iter().all(|&k| solape(&cajas[i], &cajas[k]) <= IOU_MAX) {
            guardados.push(i);
        }
    }
    guardados
}

/// `_decode`: las detecciones de cada fotograma del lote tras NMS.
fn decodificar(salida: &Tensor, metas: &[Meta], conf: f32) -> Vec<Vec<Deteccion>> {
    let (forma, datos) = salida;
    let (filas, n) = (forma[1], forma[2]);
    let nc = filas - 4;
    metas
        .iter()
        .enumerate()
        .map(|(k, meta)| {
            let pred = &datos[k * filas * n..(k + 1) * filas * n];
            let (r, dw, dh) = (meta.r as f32, meta.dw as f32, meta.dh as f32);
            let mut cajas = Vec::new();
            let mut puntos = Vec::new();
            let mut clases = Vec::new();
            for j in 0..n {
                let mut clase = 0;
                for c in 1..nc {
                    if pred[(4 + c) * n + j] > pred[(4 + clase) * n + j] {
                        clase = c;
                    }
                }
                let p = pred[(4 + clase) * n + j];
                if p <= conf {
                    continue;
                }
                let x = (pred[j] - dw) / r;
                let y = (pred[n + j] - dh) / r;
                let w = pred[2 * n + j] / r;
                let h = pred[3 * n + j] / r;
                cajas.push([x - w / 2.0, y - h / 2.0, w, h]);
                puntos.push(p);
                clases.push(clase);
            }
            let rects: Vec<Rect> = cajas.iter().map(|c| c.map(f64::from)).collect();
            nms(&rects, &puntos, conf)
                .into_iter()
                .map(|i| {
                    let [x, y, w, h] = cajas[i];
                    Deteccion { cx: x + w / 2.0, cy: y + h / 2.0, w, h, score: puntos[i], clase: clases[i] }
                })
                .collect()
        })
        .collect()
}

/// Cuántas sesiones del modelo y con cuántos hilos cada una, según los hilos
/// de la máquina. En una de 16 hilos, 8 s de vídeo pasan de 10,3 a 6,1 s frente
/// a inferir el lote entero en una sola sesión, con el mismo resultado byte a
/// byte. Más sesiones ya no dan más.
fn sesiones_e_hilos(nucleos: usize) -> (usize, Option<usize>) {
    match (nucleos / 4).min(4) {
        0 | 1 => (1, None),
        n => (n, Some(4)),
    }
}

impl Detector {
    /// Carga el modelo de `ruta` (antes, [`crate::onnx::iniciar`]).
    /// Con `gpu`, en la gráfica si se puede.
    pub fn nuevo(ruta: &Path, imgsz: usize, conf: f64, gpu: bool) -> Result<Self, String> {
        let gpu = gpu
            .then(|| crate::onnx::cargar_en_gpu(ruta).inspect_err(|e| log::info!("yolo: por el procesador: {e}")).ok())
            .flatten();
        let modelos = if gpu.is_some() { Vec::new() } else { Self::sesiones_cpu(ruta)? };
        Ok(Detector { gpu, modelos, ruta: ruta.to_path_buf(), imgsz, conf: conf as f32, tw: imgsz, th: imgsz })
    }

    pub fn en_gpu(&self) -> bool {
        self.gpu.is_some()
    }

    fn sesiones_cpu(ruta: &Path) -> Result<Vec<Modelo>, String> {
        let (sesiones, hilos) = sesiones_e_hilos(std::thread::available_parallelism().map_or(1, usize::from));
        (0..sesiones).map(|_| crate::onnx::cargar_con_hilos(ruta, hilos)).collect()
    }

    /// `set_frame_size`: con `rect` (el `VOD_RECT=1` del script) el lienzo
    /// toma la proporción del vídeo; sin él, o sin tamaño, sigue cuadrado.
    pub fn fijar_tamano(&mut self, w: usize, h: usize, rect: bool) {
        if rect && w > 0 && h > 0 {
            (self.tw, self.th) = lienzo_rect(self.imgsz, w, h);
        }
    }

    /// Lienzo actual (ancho, alto).
    pub fn lienzo(&self) -> (usize, usize) {
        (self.tw, self.th)
    }

    /// [`preparar_lote`] con el lienzo actual ([`analizar`] lo prepara en
    /// el hilo lector, sin el detector).
    #[cfg(test)]
    pub fn preparar(&self, frames: &[&[u8]], w: usize, h: usize) -> (Vec<f32>, Vec<Meta>) {
        preparar_lote(frames, w, h, self.tw, self.th)
    }

    /// `infer_prepared`: infiere un lote ya preparado y lo decodifica.
    pub fn inferir_preparado(&mut self, lote: &[f32], metas: &[Meta]) -> Result<Vec<Vec<Deteccion>>, String> {
        if metas.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(gpu) = self.gpu.as_mut() {
            let r = gpu.ejecutar(&[metas.len(), 3, self.th, self.tw], lote).and_then(|s| s.into_iter().next().ok_or("El modelo no devolvió nada".into()));
            match r {
                Ok(s) if s.0.len() == 3 && s.0[0] == metas.len() && s.0[1] >= 5 => return Ok(decodificar(&s, metas, self.conf)),
                Ok(s) => log::warn!("yolo: salida inesperada de la gráfica ({:?}); se sigue por el procesador", s.0),
                Err(e) => log::warn!("yolo: falló la gráfica ({e}); se sigue por el procesador"),
            }
            // El controlador se reinició o se quedó sin memoria: el lote se
            // repite aquí y no se vuelve a probar.
            self.modelos = Self::sesiones_cpu(&self.ruta)?;
            self.gpu = None;
        }
        let (forma, conf) = ([1, 3, self.th, self.tw], self.conf);
        let tensores: Vec<&[f32]> = lote.chunks(3 * self.th * self.tw).collect();
        if tensores.len() != metas.len() {
            return Err(format!("Lote de {} tensores para {} fotogramas", tensores.len(), metas.len()));
        }
        // Cada sesión coge el siguiente fotograma que quede, de uno en uno.
        let siguiente = AtomicUsize::new(0);
        let mut hechos: Vec<(usize, Vec<Deteccion>)> = std::thread::scope(|s| {
            let hilos: Vec<_> = self
                .modelos
                .iter_mut()
                .map(|modelo| {
                    let (siguiente, tensores) = (&siguiente, &tensores);
                    s.spawn(move || {
                        let mut suyos = Vec::new();
                        loop {
                            let i = siguiente.fetch_add(1, Ordering::Relaxed);
                            let Some(tensor) = tensores.get(i) else { return Ok(suyos) };
                            let salidas = modelo.ejecutar(&forma, tensor)?;
                            let salida = salidas.first().ok_or("El modelo no devolvió nada")?;
                            if salida.0.len() != 3 || salida.0[0] != 1 || salida.0[1] < 5 {
                                return Err(format!("Salida inesperada del modelo: {:?}", salida.0));
                            }
                            suyos.extend(decodificar(salida, &metas[i..=i], conf).into_iter().map(|d| (i, d)));
                        }
                    })
                })
                .collect();
            hilos.into_iter().map(|h| h.join().map_err(|_| "La inferencia se rompió".to_string())?).collect::<Result<Vec<_>, String>>()
        })?
        .into_iter()
        .flatten()
        .collect();
        hechos.sort_unstable_by_key(|(i, _)| *i);
        Ok(hechos.into_iter().map(|(_, d)| d).collect())
    }

}

// ------------------------------------------------------------ vídeo

// Dónde difiere del script:
// - Los fotogramas los descodifica el ffmpeg empaquetado (`crate::frames`),
//   no `cv2.VideoCapture` (los mismos bytes en un vídeo normal), y solo salen
//   por la tubería las muestras (`fc % skip == 0`, `fc` desde 1). Los fps
//   son los de la cabecera (`avg_frame_rate`, como OpenCV) y el total de
//   fotogramas, el que ffmpeg dice haber descodificado; el avance intermedio
//   se calcula con la duración de la cabecera.
// - Con `VOD_CLICK_STABILIZE=1`, la correlación de fase va en `f64`
//   (`cv::fase_correlacion`): coincide con tolerancia, no bit a bit (S8).
// - Donde el script acababa con una excepción (`VOD_CLICK_DFRAMES` <= 0 sin
//   historial, o un recorte de 1 píxel de lado al estabilizar), aquí se
//   sigue sin ese paso.

/// Lo que la app le pasaba al script: `imgsz`, `conf`, lote e hilos.
const IMGSZ: usize = 960;
const CONF: f64 = 0.30;
const LOTE: usize = 8;
const HILOS: usize = 4;

/// El modelo del cursor, relativo a los recursos.
pub(crate) const MODELO_REL: &str = "models/cursor_multi_fp32.onnx";

/// Los ajustes `VOD_*` que lee el script, con sus valores por defecto.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Ajustes {
    /// Muestras por segundo (`Config.target_fps`).
    target_fps: f64,
    /// 0 = sin límite.
    max_frames: i64,
    /// Medio lado del recuadro donde se busca el clic.
    click_half: i64,
    /// Área mínima de la mancha nueva.
    bright_min: i64,
    /// Muestras entre dos clics.
    cooldown: i64,
    /// Cuántas muestras atrás está la de referencia.
    dframes: i64,
    stabilize: bool,
    stab_pad: i64,
    stab_min_resp: f64,
    radial: bool,
    rad_sectors: i64,
    rad_min_sec: i64,
    rad_inner_max: f64,
    rad_min_pix: i64,
    rad_diag: bool,
}

impl Ajustes {
    /// Los ajustes con `var` como entorno (`_envi`, `_envf`: lo que no se
    /// entiende es el valor por defecto).
    pub(crate) fn de(var: &dyn Fn(&str) -> Option<String>) -> Ajustes {
        let f = |k: &str, d: f64| var(k).and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(d);
        let i = |k: &str, d: i64| var(k).and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(d);
        Ajustes {
            target_fps: f("VOD_TARGET_FPS", 30.0),
            max_frames: i("VOD_MAX_FRAMES", 0),
            click_half: i("VOD_CLICK_HALF", 70),
            bright_min: i("VOD_CLICK_BRIGHT", 120),
            cooldown: i("VOD_CLICK_COOLDOWN", 12),
            dframes: i("VOD_CLICK_DFRAMES", 2),
            stabilize: i("VOD_CLICK_STABILIZE", 0) != 0,
            stab_pad: i("VOD_CLICK_STAB_PAD", 24),
            stab_min_resp: f("VOD_CLICK_STAB_RESP", 0.05),
            radial: i("VOD_CLICK_RADIAL", 0) != 0,
            rad_sectors: i("VOD_CLICK_RAD_SECTORS", 8),
            rad_min_sec: i("VOD_CLICK_RAD_MINSEC", 4),
            rad_inner_max: f("VOD_CLICK_RAD_INNER", 0.22),
            rad_min_pix: i("VOD_CLICK_RAD_MINPIX", 40),
            rad_diag: i("VOD_CLICK_RAD_DIAG", 0) != 0,
        }
    }
}

/// Un evento de ratón: `move` en la punta del cursor, o `left_click`
/// (ataque, rojo/naranja) / `right_click` (mover, verde/azul). `diag` son
/// las claves `occ` e `inner` de `VOD_CLICK_RAD_DIAG`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Evento {
    pub t: f64,
    pub x: i64,
    pub y: i64,
    pub evt: &'static str,
    pub diag: Option<(i64, f64)>,
}

/// Lo que imprimía el script.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Analisis {
    pub events: Vec<Evento>,
    pub duration: f64,
    pub width: i64,
    pub height: i64,
}

/// `round(v, d)` de Python: redondeo decimal exacto, al par en el empate.
fn redondear(v: f64, d: usize) -> f64 {
    format!("{v:.d$}").parse().unwrap_or(v)
}

/// `HOTSPOT` / `_tip`: la punta del cursor, en `float32` como numpy.
fn punta(d: &Deteccion) -> (f32, f32) {
    let (fx, fy): (f64, f64) = match d.clase {
        1 => (0.07, 0.05),
        2 => (0.03, 0.01),
        3 => (0.49, 0.49),
        _ => (0.06, 0.01),
    };
    let (fx, fy) = (fx as f32, fy as f32);
    (d.cx - d.w * 0.5 + fx * d.w, d.cy - d.h * 0.5 + fy * d.h)
}

/// `a[i:j]` de Python en una dimensión de `n` (los negativos cuentan desde
/// el final): `[inicio, fin)`, vacío si `fin <= inicio`.
fn corte(i: i64, j: i64, n: usize) -> (usize, usize) {
    let n = n as i64;
    let f = |v: i64| if v < 0 { (v + n).max(0) } else { v.min(n) };
    let (a, b) = (f(i), f(j));
    (a as usize, b.max(a) as usize)
}

/// Filas `ys` y columnas `xs` de una imagen BGR de ancho `w`.
fn recorte(fr: &[u8], w: usize, (y0, y1): (usize, usize), (x0, x1): (usize, usize)) -> Vec<u8> {
    let mut v = Vec::with_capacity((y1 - y0) * (x1 - x0) * 3);
    for y in y0..y1 {
        v.extend_from_slice(&fr[(y * w + x0) * 3..(y * w + x1) * 3]);
    }
    v
}

/// `_estimate_shift`: traslación del fondo de `prev` a `now` (BGR `w × h`)
/// por correlación de fase sobre el gris con ventana de Hann: `(dx, dy,
/// respuesta)`.
pub(crate) fn estimar_desplazamiento(prev: &[u8], now: &[u8], w: usize, h: usize) -> (f64, f64, f64) {
    let gris = |f: &[u8]| -> Vec<f32> {
        f.chunks_exact(3).map(|p| crate::cv::bgr_a_gris(p[0], p[1], p[2]) as f32).collect()
    };
    let hann = crate::cv::ventana_hann(w, h);
    let ((dx, dy), resp) = crate::cv::fase_correlacion(&gris(prev), &gris(now), w, h, Some(&hann));
    (dx, dy, resp)
}

/// `MOVE_RANGES` (bit 0) y `ATK_RANGES` (bits 1 a 3) en HSV de OpenCV.
const RANGOS: [(crate::cv::Hsv, crate::cv::Hsv); 4] = [
    ([40, 90, 110], [130, 255, 255]),
    ([0, 150, 140], [12, 255, 255]),
    ([13, 150, 140], [26, 255, 255]),
    ([160, 150, 140], [180, 255, 255]),
];

/// Un clic: tipo, punto y las claves de diagnóstico.
type Golpe = (&'static str, i64, i64, Option<(i64, f64)>);

/// `_click_kind`: si junto a la punta `(tx, ty)` de `fr` aparecieron de golpe
/// (respecto a `prev`) bastantes píxeles de color de clic en una mancha.
#[allow(clippy::too_many_arguments)]
fn clic_tipo(fr: &[u8], prev: &[u8], w: usize, h: usize, tx: f32, ty: f32, cur_w: f32, cur_h: f32, aj: &Ajustes) -> Option<Golpe> {
    let half = aj.click_half;
    let pad = if aj.stabilize { aj.stab_pad } else { 0 };
    // `int()` de numpy: trunca.
    let (itx, ity) = (tx as i64, ty as i64);
    let cx0 = (itx - half - pad).max(0);
    let cx1 = (itx + half + pad).min(w as i64);
    let cy0 = (ity - half - pad).max(0);
    let cy1 = (ity + half + pad).min(h as i64);
    let (ys, xs) = (corte(cy0, cy1, h), corte(cx0, cx1, w));
    let (cw, ch) = (xs.1 - xs.0, ys.1 - ys.0);
    if cw == 0 || ch == 0 {
        return None;
    }
    let ctx = recorte(fr, w, ys, xs);
    let mut ctx_p = recorte(prev, w, ys, xs);
    if aj.stabilize && cw > 1 && ch > 1 {
        let (dx, dy, resp) = estimar_desplazamiento(&ctx_p, &ctx, cw, ch);
        if resp >= aj.stab_min_resp && (dx.abs() > 0.5 || dy.abs() > 0.5) {
            // La matriz va en `np.float32`.
            ctx_p = crate::cv::desplazar(&ctx_p, cw, ch, 3, dx as f32 as f64, dy as f32 as f64);
        }
    }
    // La caja interna (± click_half), relativa al contexto.
    let (ix0, iy0) = (itx - half - cx0, ity - half - cy0);
    let (rys, rxs) = (corte(iy0.max(0), iy0 + 2 * half, ch), corte(ix0.max(0), ix0 + 2 * half, cw));
    let (rw, rh) = (rxs.1 - rxs.0, rys.1 - rys.0);
    if rw == 0 || rh == 0 {
        return None;
    }
    let (x0, y0) = (cx0 + ix0.max(0), cy0 + iy0.max(0));
    let ahora = crate::cv::clasificar(&recorte(&ctx, cw, rys, rxs), &RANGOS);
    let antes = crate::cv::clasificar(&recorte(&ctx_p, cw, rys, rxs), &RANGOS);
    // La esquina del cursor no cuenta (su dorado).
    let (cxr, cyr) = (itx - x0, ity - y0);
    let (ex, ey) = (cur_w as i64 + 6, cur_h as i64 + 6);
    let (eys, exs) = (corte((cyr - 6).max(0), cyr + ey, rh), corte((cxr - 6).max(0), cxr + ex, rw));
    let n = rw * rh;
    let (mut mv, mut at) = (vec![false; n], vec![false; n]);
    for i in 0..n {
        let (y, x) = (i / rw, i % rw);
        if (eys.0..eys.1).contains(&y) && (exs.0..exs.1).contains(&x) {
            continue;
        }
        // Nuevo por grupo de rangos: `now & ~old` de cada máscara.
        mv[i] = ahora[i] & 1 != 0 && antes[i] & 1 == 0;
        at[i] = ahora[i] & 0b1110 != 0 && antes[i] & 0b1110 == 0;
    }
    let combinada: Vec<bool> = mv.iter().zip(&at).map(|(&a, &b)| a | b).collect();
    // La mancha mayor (la primera si empatan, como `np.argmax`).
    let (manchas, etiquetas) = crate::cv::componentes_etiquetas(&combinada, rw, rh);
    let mut k = manchas.first().map(|_| 0)?;
    for (j, m) in manchas.iter().enumerate() {
        if m.area > manchas[k].area {
            k = j;
        }
    }
    if (manchas[k].area as i64) < aj.bright_min {
        return None;
    }
    let et = k as u32 + 1;
    let (mut n_mv, mut n_at) = (0usize, 0usize);
    for i in (0..n).filter(|&i| etiquetas[i] == et) {
        n_mv += mv[i] as usize;
        n_at += at[i] as usize;
    }
    let tipo = if n_at > n_mv { "left_click" } else { "right_click" };
    let (mut px, mut py) = (tx as f64, ty as f64);
    let mut diag = None;
    if aj.radial || aj.rad_diag {
        let (mut occ, mut interior, mut ok) = (0i64, 1.0f64, false);
        let pts: Vec<(f64, f64)> =
            (0..n).filter(|&i| combinada[i]).map(|i| ((i % rw) as f64, (i / rw) as f64)).collect();
        if pts.len() as i64 >= aj.rad_min_pix && !pts.is_empty() {
            // Sumas de enteros: exactas, como la media de numpy.
            let cuantos = pts.len() as f64;
            let ux = pts.iter().map(|p| p.0).sum::<f64>() / cuantos;
            let uy = pts.iter().map(|p| p.1).sum::<f64>() / cuantos;
            let d: Vec<(f64, f64)> = pts.iter().map(|&(x, y)| (x - ux, y - uy)).collect();
            let rr: Vec<f64> = d.iter().map(|&(a, b)| (a * a + b * b).sqrt()).collect();
            let rmax = rr.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if rmax >= 8.0 {
                let s = aj.rad_sectors;
                let pi = std::f64::consts::PI;
                let sectores: std::collections::BTreeSet<i64> = d
                    .iter()
                    .map(|&(a, b)| (((b.atan2(a) + pi) / (2.0 * pi) * s as f64) as i32 as i64).max(0).min(s - 1))
                    .collect();
                occ = sectores.len() as i64;
                interior = rr.iter().filter(|&&r| r < 0.4 * rmax).count() as f64 / rr.len() as f64;
                ok = occ >= aj.rad_min_sec && interior <= aj.rad_inner_max;
                (px, py) = (x0 as f64 + ux, y0 as f64 + uy);
            }
        }
        if aj.radial && !ok {
            return None;
        }
        if aj.rad_diag {
            diag = Some((occ, redondear(interior, 3)));
        }
    }
    Some((tipo, px as i64, py as i64, diag))
}

/// El estado de `_click_pass`, muestra a muestra y en orden.
struct Clics<'a> {
    aj: &'a Ajustes,
    w: usize,
    h: usize,
    /// Muestras desde el último clic (`click_state["since"]`).
    desde: i64,
    /// Las últimas muestras con cursor (`frame_hist`).
    historial: VecDeque<Vec<u8>>,
}

impl<'a> Clics<'a> {
    fn nuevo(aj: &'a Ajustes, w: usize, h: usize) -> Self {
        Clics { aj, w, h, desde: 999, historial: VecDeque::new() }
    }

    /// La muestra `fr` del instante `t` con sus detecciones. Devuelve el
    /// fotograma que ya no se guarda, para reutilizar su memoria.
    fn paso(&mut self, t: f64, fr: Vec<u8>, dets: &[Deteccion], eventos: &mut Vec<Evento>) -> Option<Vec<u8>> {
        self.desde += 1;
        // El cursor con más confianza (el primero si empatan, como `max`).
        let mejor = dets.iter().filter(|d| d.clase < 4).fold(None::<&Deteccion>, |m, d| match m {
            Some(b) if b.score >= d.score => Some(b),
            _ => Some(d),
        });
        let Some(d) = mejor else { return Some(fr) };
        let (tx, ty) = punta(d);
        eventos.push(Evento { t, x: tx as i64, y: ty as i64, evt: "move", diag: None });
        let df = self.aj.dframes;
        let n = self.historial.len();
        let referencia = if df > 0 { (n as i64 >= df).then(|| n - df as usize) } else { (n > 0).then_some(0) };
        // Durante el enfriamiento el script lo calculaba y lo tiraba.
        if let Some(k) = referencia.filter(|_| self.desde >= self.aj.cooldown) {
            if let Some((evt, x, y, diag)) = clic_tipo(&fr, &self.historial[k], self.w, self.h, tx, ty, d.w, d.h, self.aj) {
                eventos.push(Evento { t, x, y, evt, diag });
                self.desde = 0;
            }
        }
        self.historial.push_back(fr);
        if self.historial.len() as i64 > (df + 2).max(0) {
            return self.historial.pop_front();
        }
        None
    }
}

/// Lo que necesita [`analizar`].
pub(crate) struct Entrada<'a> {
    pub ffmpeg: &'a str,
    pub video: &'a str,
    pub modelo: &'a Path,
    /// El entorno (`VOD_*`).
    pub var: &'a dyn Fn(&str) -> Option<String>,
}

#[derive(Debug)]
pub(crate) enum Fallo {
    /// Se pidió parar.
    Parada,
    Error(String),
}

/// El filtro que deja pasar solo las muestras (`(n + 1) % paso == 0`).
fn filtro_muestras(paso: usize) -> Option<String> {
    (paso > 1).then(|| format!("select='not(mod(n+1\\,{paso}))'"))
}

/// Analiza un VOD como `yolo_backend.py` (ONNX Runtime ya iniciado).
///
/// - `progreso` recibe lo que el script escribía como `PROGRESS:<pct>` y
///   `aviso` el resto de sus líneas de stderr.
/// - `parar` se mira en cada lote (y al acabar); `lanzado` recibe el PID del
///   ffmpeg que lee el vídeo (matarlo al cancelar corta la lectura) y 0 antes
///   de esperarlo.
pub(crate) fn analizar(
    e: &Entrada,
    parar: &dyn Fn() -> bool,
    lanzado: &mut dyn FnMut(u32),
    progreso: &mut dyn FnMut(f64),
    aviso: &mut dyn FnMut(String),
) -> Result<Analisis, Fallo> {
    let aj = Ajustes::de(e.var);
    let mut det = Detector::nuevo(e.modelo, IMGSZ, CONF, (e.var)("VOD_EP").as_deref() != Some("cpu")).map_err(Fallo::Error)?;
    let nombre = e.modelo.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    aviso(format!(
        "[YOLO] modelo={nombre} imgsz={IMGSZ} batch={LOTE} workers={HILOS} providers=['{}']",
        if det.en_gpu() { "WebGpuExecutionProvider" } else { "CPUExecutionProvider" }
    ));
    aviso(format!("[HARDWARE] Aceleracion GPU Activa: {}", if det.en_gpu() { "True" } else { "False" }));

    let (info, fps) = std::thread::scope(|s| {
        let fps = s.spawn(|| crate::frames::fps_del_video(e.ffmpeg, e.video));
        (crate::proc::video_info(e.ffmpeg, e.video), fps.join().ok().flatten())
    });
    // Como `cap.isOpened()` en falso: un resultado vacío, no un error.
    let Some((w, h, dur)) = info else {
        return Ok(Analisis { events: Vec::new(), duration: 0.0, width: 0, height: 0 });
    };
    let (w, h) = (w as usize, h as usize);
    let fps = fps.filter(|&f| f > 0.0).unwrap_or(30.0);
    let total = dur.map_or(0, |d| (d * fps + 0.5).floor() as i64);
    let paso = (fps / aj.target_fps).round_ties_even();
    if !paso.is_finite() {
        return Err(Fallo::Error(format!("VOD_TARGET_FPS no válido ({})", aj.target_fps)));
    }
    let paso = (paso as i64).max(1) as usize;
    det.fijar_tamano(w, h, true);
    let (tw, th) = det.lienzo();
    aviso(format!("[YOLO] entrada de red: {tw}x{th}"));

    // Los mismos bytes que por CPU, sin bajar de la gráfica los que no se usan.
    let d = crate::frames::Descodificacion::de(e.ffmpeg, e.video);
    let filtro = d.filtro(filtro_muestras(paso).as_deref(), crate::frames::Bajada::ComoCpu, None);
    let peticion = crate::frames::Peticion {
        video: e.video,
        // `verbose` para la cuenta final de fotogramas descodificados.
        loglevel: "verbose",
        entrada: d.entrada(),
        filtro: filtro.as_deref(),
        salida: &["-fps_mode", "passthrough", "-an", "-sn", "-dn"],
        pixel: crate::frames::Pixel::Bgr24,
        ancho: w,
        alto: h,
    };
    let cuenta = std::sync::Arc::new(std::sync::Mutex::new(None::<u64>));
    let cuenta_hilo = cuenta.clone();
    let mut lector = crate::frames::Lector::lanzar(e.ffmpeg, &peticion, move |linea| {
        if let Some(n) = crate::frames::descodificados(&String::from_utf8_lossy(linea)) {
            if let Ok(mut c) = cuenta_hilo.lock() {
                *c = Some(n);
            }
        }
    })
    .map_err(|err| Fallo::Error(format!("no se pudo lanzar ffmpeg: {err}")))?;
    if let Some(pid) = lector.id() {
        lanzado(pid);
    }

    let max_frames = aj.max_frames;
    let mut eventos = Vec::new();
    // Un hilo lee las muestras y prepara cada lote (el productor y el
    // preproceso del script) mientras este infiere el anterior y busca los
    // clics, en orden. El lote preparado espera a que se recoja: como mucho
    // hay uno listo y otro en inferencia.
    type Preparado = (Vec<(usize, Vec<u8>)>, Vec<f32>, Vec<Meta>);
    let (r, lector, leidas, superado, err_lectura) = std::thread::scope(|s| {
        let (dar, recibir) = std::sync::mpsc::sync_channel::<Preparado>(0);
        let (devolver, libres) = std::sync::mpsc::channel::<Vec<u8>>();
        let productor = s.spawn(move || {
            let (mut k, mut superado, mut err) = (0usize, false, None);
            let mut lote: Vec<(usize, Vec<u8>)> = Vec::with_capacity(LOTE);
            let enviar = |lote: Vec<(usize, Vec<u8>)>| {
                let (tensor, metas) = {
                    let frames: Vec<&[u8]> = lote.iter().map(|(_, f)| f.as_slice()).collect();
                    preparar_lote(&frames, w, h, tw, th)
                };
                dar.send((lote, tensor, metas)).is_ok()
            };
            loop {
                let mut buf = libres.try_recv().unwrap_or_default();
                match lector.siguiente(&mut buf) {
                    Ok(true) => {
                        k += 1;
                        let fc = k * paso;
                        if max_frames > 0 && fc as i64 > max_frames {
                            superado = true;
                            break;
                        }
                        lote.push((fc, buf));
                        if lote.len() >= LOTE && !enviar(std::mem::replace(&mut lote, Vec::with_capacity(LOTE))) {
                            return (lector, k, superado, err);
                        }
                    }
                    Ok(false) => break,
                    Err(fallo) => {
                        err = Some(fallo);
                        break;
                    }
                }
            }
            if err.is_none() && !lote.is_empty() {
                enviar(lote);
            }
            (lector, k, superado, err)
        });
        let mut consumir = |recibir: std::sync::mpsc::Receiver<Preparado>| -> Result<(), Fallo> {
            let mut clics = Clics::nuevo(&aj, w, h);
            loop {
                if parar() {
                    return Err(Fallo::Parada);
                }
                let Ok((lote, tensor, metas)) = recibir.recv() else { break };
                let lleno = lote.len() >= LOTE;
                let fc_ultimo = lote.last().map_or(0, |(fc, _)| *fc);
                let dets = det.inferir_preparado(&tensor, &metas).map_err(Fallo::Error)?;
                for ((fc, fr), d) in lote.into_iter().zip(dets) {
                    if let Some(b) = clics.paso(fc as f64 / fps, fr, &d, &mut eventos) {
                        let _ = devolver.send(b);
                    }
                }
                // El script avisaba tras cada lote completo.
                if lleno && total > 0 {
                    let pct = fc_ultimo as f64 / total as f64 * 100.0;
                    progreso(format!("{pct:.1}").parse().unwrap_or(pct));
                    aviso(format!("Analizando VOD: {:.1} min ({pct:.1}%)", fc_ultimo as f64 / fps / 60.0));
                }
            }
            if parar() {
                return Err(Fallo::Parada);
            }
            Ok(())
        };
        // `recibir` se suelta al volver: si se corta antes, el productor deja
        // de leer en su siguiente envío.
        let r = consumir(recibir);
        let (lector, k, superado, err) = productor.join().expect("productor de fotogramas");
        (r, lector, k, superado, err)
    });

    // Antes de esperar a ffmpeg se olvida su PID: en cuanto termine, Windows
    // puede dárselo a otro proceso y una cancelación tardía lo mataría.
    lanzado(0);
    if let Err(f) = r {
        drop(lector);
        return Err(f);
    }
    if let Some(err) = err_lectura {
        drop(lector);
        return Err(Fallo::Error(format!("leyendo fotogramas: {err}")));
    }
    if superado {
        // Ya no hace falta el resto del vídeo.
        drop(lector);
    } else {
        // Como `cv2.VideoCapture`: un vídeo que se rompe a medias se da por
        // acabado ahí.
        match lector.terminar() {
            Ok(s) if s.success() => {}
            otro => log::warn!("yolo: ffmpeg terminó mal ({otro:?}); se usa lo leído"),
        }
    }
    if parar() {
        return Err(Fallo::Parada);
    }
    let ultimo = if superado {
        max_frames as u64
    } else {
        let n = cuenta.lock().ok().and_then(|c| *c).unwrap_or((leidas * paso) as u64);
        if max_frames > 0 { n.min(max_frames as u64) } else { n }
    };
    aviso(format!("[YOLO] Analisis finalizado. eventos={}", eventos.len()));
    Ok(Analisis { events: eventos, duration: ultimo as f64 / fps, width: w as i64, height: h as i64 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sesiones_segun_el_procesador() {
        assert_eq!(sesiones_e_hilos(4), (1, None));
        assert_eq!(sesiones_e_hilos(8), (2, Some(4)));
        assert_eq!(sesiones_e_hilos(16), (4, Some(4)));
        assert_eq!(sesiones_e_hilos(32), (4, Some(4)));
    }

    #[test]
    fn lienzo_y_letterbox_como_el_script() {
        assert_eq!(lienzo_rect(960, 1920, 1080), (960, 544));
        assert_eq!(lienzo_rect(960, 2560, 1440), (960, 544));
        assert_eq!(lienzo_rect(960, 1280, 1024), (960, 768));
        // 960·3/4/32 = 22,5: `round` va al par.
        assert_eq!(lienzo_rect(960, 1600, 1200), (960, 704));
        assert_eq!(lienzo_rect(960, 4000, 10), (960, 32));
        assert_eq!(meta_de(1920, 1080, 960, 544), (Meta { r: 0.5, dw: 0, dh: 2 }, 960, 540));
        assert_eq!(meta_de(2560, 1440, 960, 544), (Meta { r: 0.375, dw: 0, dh: 2 }, 960, 540));
        assert_eq!(meta_de(1920, 1080, 960, 960), (Meta { r: 0.5, dw: 0, dh: 210 }, 960, 540));
        assert_eq!(meta_de(1080, 1920, 960, 544), (Meta { r: 544.0 / 1920.0, dw: 327, dh: 0 }, 306, 544));
    }

    /// RGB en planos, por `1/255` en `float`, gris 114 fuera de la imagen.
    #[test]
    fn la_entrada_es_rgb_sobre_gris() {
        let (w, h, tw, th) = (4, 2, 4, 4);
        let fr: Vec<u8> = (0..w * h).flat_map(|_| [10u8, 20, 30]).collect();
        let mut out = vec![0f32; 3 * tw * th];
        let meta = preparar_uno(&fr, w, h, tw, th, &mut out);
        assert_eq!(meta, Meta { r: 1.0, dw: 0, dh: 1 });
        let k = (1.0f64 / 255.0) as f32;
        let en = |c: usize, y: usize, x: usize| out[c * tw * th + y * tw + x];
        assert_eq!([en(0, 1, 0), en(1, 1, 0), en(2, 2, 3)], [30.0 * k, 20.0 * k, 10.0 * k]);
        assert_eq!([en(0, 0, 0), en(2, 3, 3)], [114.0 * k; 2]);
        // Multiplicar no es dividir: en 126 de los 256 bytes cambia el bit bajo.
        assert_ne!(tabla_255(), std::array::from_fn::<f32, 256, _>(|v| v as f32 / 255.0));
    }

    /// Salida hecha a mano: 2 imágenes, 2 clases, 4 anclas.
    #[test]
    fn decodifica_como_el_script() {
        let (n, filas) = (4, 6);
        let mut d = vec![0f32; 2 * filas * n];
        let mut ancla = |k: usize, j: usize, v: [f32; 6]| {
            for (f, x) in v.into_iter().enumerate() {
                d[k * filas * n + f * n + j] = x;
            }
        };
        ancla(0, 0, [480.0, 272.0, 20.0, 10.0, 0.1, 0.9]); // clase 1
        ancla(0, 1, [482.0, 272.0, 20.0, 10.0, 0.8, 0.2]); // solapa con la 0: fuera
        ancla(0, 2, [100.0, 50.0, 8.0, 8.0, 0.3, 0.3]); // 0,3 no pasa de 0,3
        ancla(0, 3, [100.0, 50.0, 8.0, 8.0, 0.5, 0.5]); // empate de clases: la 0
        ancla(1, 2, [10.0, 10.0, 4.0, 4.0, 0.31, 0.0]);
        let metas = [Meta { r: 0.5, dw: 0, dh: 2 }, Meta { r: 0.375, dw: 0, dh: 2 }];
        let r = decodificar(&(vec![2, filas, n], d), &metas, 0.3);
        let det = |cx, cy, w, h, score, clase| Deteccion { cx, cy, w, h, score, clase };
        assert_eq!(r[0], [det(960.0, 540.0, 40.0, 20.0, 0.9, 1), det(200.0, 96.0, 16.0, 16.0, 0.5, 0)]);
        let (x, w) = (10.0f32 / 0.375, 4.0f32 / 0.375);
        let y = 8.0f32 / 0.375;
        assert_eq!(r[1], [det((x - w / 2.0) + w / 2.0, (y - w / 2.0) + w / 2.0, w, w, 0.31, 0)]);
    }

    #[test]
    fn nms_como_opencv() {
        let c = |x: f64| [x, 0.0, 10.0, 10.0];
        let l = |x: f64| [x, 0.0, 30.0, 10.0];
        // IoU 0,5 justo se queda (`<=`); más, fuera.
        assert_eq!(nms(&[l(0.0), l(10.0)], &[0.9, 0.8], 0.3), [0, 1]);
        assert_eq!(nms(&[l(0.0), l(9.0)], &[0.9, 0.8], 0.3), [0]);
        // Empate: estable, el índice menor primero (y se lleva la caja).
        assert_eq!(nms(&[c(50.0), c(0.0), c(1.0), c(100.0)], &[0.7, 0.7, 0.7, 0.9], 0.3), [3, 0, 1]);
        // Por debajo del umbral no entra; dos cajas sin área cuentan como iguales
        // (`jaccardDistance` da 0) y una sin área no solapa con otra que sí tiene.
        assert_eq!(nms(&[c(0.0), c(0.0)], &[0.3, 0.2], 0.3), Vec::<usize>::new());
        assert_eq!(nms(&[[0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0]], &[0.9, 0.8], 0.3), [0]);
        assert_eq!(nms(&[[1.0, 1.0, 0.0, 0.0], c(0.0)], &[0.9, 0.8], 0.3), [0, 1]);
        assert_eq!(nms(&[], &[], 0.3), Vec::<usize>::new());
        // Coordenadas negativas (cajas que salen por el borde).
        assert_eq!(nms(&[[-5.0, -5.0, 10.0, 10.0], [-4.0, -5.0, 10.0, 10.0]], &[0.9, 0.8], 0.3), [0]);
    }

    /// El script del detector: guarda cada lote preparado en `t{i}.bin`, las
    /// detecciones en `dets.json` y los segundos de cada lote.
    const SCRIPT: &str = r#"
import sys, os, json, time, numpy as np
os.environ['VOD_EP'] = 'cpu'; os.environ['VOD_RECT'] = '1'
sys.path.insert(0, sys.argv[1])
import yolo_backend as yb
frames, w, h, out = sys.argv[3], int(sys.argv[4]), int(sys.argv[5]), sys.argv[6]
d = yb.YoloCursorDetector(sys.argv[2], 960, 0.30)
d.set_frame_size(w, h)
fr = np.fromfile(frames, np.uint8).reshape(-1, h, w, 3)
dets, tiempos = [], []
for i in range(0, len(fr), 8):
    t0 = time.perf_counter()
    batch, metas = d._preprocess(list(fr[i:i + 8]))
    t1 = time.perf_counter()
    r = d.infer_prepared(batch, metas)
    tiempos.append([t1 - t0, time.perf_counter() - t1])
    batch.astype('<f4').tofile(os.path.join(out, 't%d.bin' % (i // 8)))
    dets += [[[float(v) for v in x[:5]] + [x[5]] for x in f] for f in r]
json.dump({'tw': d.tw, 'th': d.th, 'dets': dets, 'tiempos': tiempos}, open(os.path.join(out, 'dets.json'), 'w'))
"#;

    /// Un vídeo sintético `w × h` de 50 fotogramas: dos campeones de fondo
    /// con ruido y tres cursores que se mueven en línea recta, en BGR crudo.
    fn fotogramas(ffmpeg: &str, raiz: &Path, dir: &Path, w: usize, h: usize) -> Vec<u8> {
        let video = dir.join(format!("v{h}.mp4"));
        let crudo = dir.join(format!("f{h}.bgr"));
        let e = h as f64 / 1440.0 * 1.4;
        let filtro = format!(
            "[0][1]hstack,scale={w}:{h}:flags=neighbor,noise=alls=25:allf=t+u,format=rgba[bg];\
             [2]scale=iw*{e}:-1[c1];[3]scale=iw*{e}:-1[c2];[4]scale=iw*{e}:-1[c3];\
             [bg][c1]overlay=x='{a}+37*n':y='{b}+11*n'[a];[a][c2]overlay=x='{c}-23*n':y='{d}+7*n'[b];\
             [b][c3]overlay=x='{f}+5*n':y='{g}+19*n',format=yuv420p",
            a = w / 8,
            b = h / 7,
            c = w * 7 / 10,
            d = h * 6 / 10,
            f = w / 2,
            g = h / 5
        );
        let mut cmd = std::process::Command::new(ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "error", "-y"]);
        for img in ["public/champions/Ahri.png", "public/champions/Garen.png", "assets/cursors/hand1.png", "assets/cursors/singletargetenemy.png", "assets/cursors/hoverenemy.png"] {
            cmd.args(["-loop", "1", "-i"]).arg(raiz.join(img));
        }
        let st = cmd.args(["-filter_complex", &filtro, "-frames:v", "50", "-c:v", "libx264", "-crf", "16"]).arg(&video).status().unwrap();
        assert!(st.success());
        let st = std::process::Command::new(ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(&video)
            .args(["-f", "rawvideo", "-pix_fmt", "bgr24"])
            .arg(&crudo)
            .status()
            .unwrap();
        assert!(st.success());
        std::fs::read(&crudo).unwrap()
    }

    /// Paridad con `YoloCursorDetector` del script sobre los mismos
    /// fotogramas (1440p y 1080p): lote preparado bit a bit, mismas
    /// detecciones (cajas a 1e-3 px, confianza a 1e-5) y tiempos por lote.
    /// Pide `LR_ONNX_DLL`, `LR_PYTHON` (el de `python_scripts/setup_runtime.ps1`) y `LR_FFMPEG`.
    #[test]
    fn deteccion_igual_que_python() {
        let var = |k: &str| std::env::var(k).ok();
        let (Some(dll), Some(python), Some(ffmpeg)) = (var("LR_ONNX_DLL"), var("LR_PYTHON"), var("LR_FFMPEG")) else {
            return;
        };
        crate::onnx::iniciar(Path::new(&dll)).unwrap();
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let modelo = raiz.join("models").join("cursor_multi_fp32.onnx");
        let dir = std::env::temp_dir().join(format!("lr_yolo_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut det = Detector::nuevo(&modelo, 960, 0.30, false).unwrap();
        for (w, h) in [(2560usize, 1440usize), (1920, 1080)] {
            let crudo = fotogramas(&ffmpeg, &raiz, &dir, w, h);
            let out = std::process::Command::new(&python)
                .args(["-c", SCRIPT])
                .arg(raiz.join("python_scripts"))
                .arg(&modelo)
                .arg(dir.join(format!("f{h}.bgr")))
                .arg(w.to_string())
                .arg(h.to_string())
                .arg(&dir)
                .output()
                .unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            let py: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("dets.json")).unwrap()).unwrap();

            det.fijar_tamano(w, h, true);
            assert_eq!((py["tw"].as_u64().unwrap() as usize, py["th"].as_u64().unwrap() as usize), det.lienzo());
            let frames: Vec<&[u8]> = crudo.chunks_exact(w * h * 3).collect();
            let (mut n_det, mut d_caja, mut d_score) = (0usize, 0f64, 0f64);
            let (mut t_rs, mut t_py) = ((0f64, 0f64), (0f64, 0f64));
            for (b, lote) in frames.chunks(8).enumerate() {
                let t0 = std::time::Instant::now();
                let (tensor, metas) = det.preparar(lote, w, h);
                let t1 = std::time::Instant::now();
                let rs = det.inferir_preparado(&tensor, &metas).unwrap();
                let (tp, ti) = ((t1 - t0).as_secs_f64(), t1.elapsed().as_secs_f64());
                let tpy = &py["tiempos"][b];
                if b > 0 {
                    // El primer lote calienta la sesión: fuera de la media.
                    t_rs = (t_rs.0 + tp, t_rs.1 + ti);
                    t_py = (t_py.0 + tpy[0].as_f64().unwrap(), t_py.1 + tpy[1].as_f64().unwrap());
                }

                let bits = std::fs::read(dir.join(format!("t{b}.bin"))).unwrap();
                assert_eq!(bits.len(), tensor.len() * 4, "{h}p lote {b}");
                assert!(
                    tensor.iter().zip(bits.chunks_exact(4)).all(|(x, c)| x.to_bits() == u32::from_le_bytes([c[0], c[1], c[2], c[3]])),
                    "{h}p lote {b}: el tensor no es bit a bit el del script"
                );
                for (k, dets) in rs.iter().enumerate() {
                    let esp = py["dets"][b * 8 + k].as_array().unwrap();
                    assert_eq!(dets.len(), esp.len(), "{h}p fotograma {}", b * 8 + k);
                    for (d, e) in dets.iter().zip(esp) {
                        let e: Vec<f64> = e.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
                        assert_eq!(d.clase, e[5] as usize);
                        for (a, b) in [d.cx, d.cy, d.w, d.h].iter().zip(&e) {
                            d_caja = d_caja.max((*a as f64 - b).abs());
                        }
                        d_score = d_score.max((d.score as f64 - e[4]).abs());
                        n_det += 1;
                    }
                }
            }
            let lotes = (frames.len().div_ceil(8) - 1) as f64;
            println!(
                "{w}x{h}: {} fotogramas, {n_det} detecciones, tensores bit a bit; max |caja| = {d_caja:e} px, max |score| = {d_score:e}; \
                 por lote (sin el primero) Rust {:.3} s (preparar {:.3} + inferir {:.3}) vs Python {:.3} s ({:.3} + {:.3})",
                frames.len(),
                (t_rs.0 + t_rs.1) / lotes,
                t_rs.0 / lotes,
                t_rs.1 / lotes,
                (t_py.0 + t_py.1) / lotes,
                t_py.0 / lotes,
                t_py.1 / lotes
            );
            assert!(n_det > 0);
            assert!(d_caja <= 1e-3 && d_score <= 1e-5, "{d_caja} {d_score}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // -------------------------------------------------------- vídeo

    /// `repr(float)` de Python (lo que escribe `json.dumps`).
    fn repr(v: f64) -> String {
        if v.is_nan() {
            return "NaN".into();
        }
        if v.is_infinite() {
            return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
        }
        if v == 0.0 {
            return if v.is_sign_negative() { "-0.0" } else { "0.0" }.into();
        }
        let s = format!("{v:e}");
        let (m, e) = s.split_once('e').unwrap();
        let e: i32 = e.parse().unwrap();
        let (signo, m) = m.strip_prefix('-').map_or(("", m), |r| ("-", r));
        let dig: String = m.chars().filter(|&c| c != '.').collect();
        let n = dig.len() as i32;
        let cuerpo = if (-4..16).contains(&e) {
            if e < 0 {
                format!("0.{}{dig}", "0".repeat((-e - 1) as usize))
            } else if n <= e + 1 {
                format!("{dig}{}.0", "0".repeat((e + 1 - n) as usize))
            } else {
                format!("{}.{}", &dig[..(e + 1) as usize], &dig[(e + 1) as usize..])
            }
        } else {
            let resto = if n > 1 { format!(".{}", &dig[1..]) } else { String::new() };
            format!("{}{resto}e{}{:02}", &dig[..1], if e < 0 { '-' } else { '+' }, e.abs())
        };
        format!("{signo}{cuerpo}")
    }

    /// El `print(json.dumps(result))` del script.
    fn json_python(a: &Analisis) -> String {
        let ev: Vec<String> = a
            .events
            .iter()
            .map(|e| {
                let diag = e.diag.map_or(String::new(), |(o, i)| format!(", \"occ\": {o}, \"inner\": {}", repr(i)));
                format!("{{\"t\": {}, \"x\": {}, \"y\": {}, \"evt\": \"{}\"{diag}}}", repr(e.t), e.x, e.y, e.evt)
            })
            .collect();
        format!(
            "{{\"events\": [{}], \"duration\": {}, \"width\": {}, \"height\": {}}}",
            ev.join(", "),
            repr(a.duration),
            a.width,
            a.height
        )
    }

    #[test]
    fn json_y_redondeo_como_python() {
        for (v, s) in [
            (1.0 / 30.0, "0.03333333333333333"),
            (2.0, "2.0"),
            (8.0, "8.0"),
            (0.0001, "0.0001"),
            (0.00001, "1e-05"),
            (1.5e-7, "1.5e-07"),
            (1e16, "1e+16"),
            (123456789012345.6, "123456789012345.6"),
            (-0.5, "-0.5"),
            (241.0 / 60.0, "4.016666666666667"),
        ] {
            assert_eq!(repr(v), s);
        }
        // `round(x, 3)`: el valor binario exacto, al par en el empate.
        // 0.2225 es 0.22250000000000000333… en binario: sube (como Python).
        assert_eq!(redondear(0.2225, 3), 0.223);
        assert_eq!(redondear(0.0005, 3), 0.001);
        assert_eq!(redondear(0.0625, 3), 0.062);
        assert_eq!(redondear(1.0, 3), 1.0);
        assert_eq!(redondear(2.0 / 3.0, 3), 0.667);
        let a = Analisis {
            events: vec![
                Evento { t: 0.5, x: 10, y: -2, evt: "move", diag: None },
                Evento { t: 0.5, x: 11, y: 3, evt: "left_click", diag: Some((5, 0.125)) },
            ],
            duration: 1.0,
            width: 1920,
            height: 1080,
        };
        assert_eq!(
            json_python(&a),
            "{\"events\": [{\"t\": 0.5, \"x\": 10, \"y\": -2, \"evt\": \"move\"}, {\"t\": 0.5, \"x\": 11, \"y\": 3, \"evt\": \"left_click\", \"occ\": 5, \"inner\": 0.125}], \"duration\": 1.0, \"width\": 1920, \"height\": 1080}"
        );
        let vacio = Analisis { events: vec![], duration: 0.0, width: 0, height: 0 };
        assert_eq!(json_python(&vacio), "{\"events\": [], \"duration\": 0.0, \"width\": 0, \"height\": 0}");
    }

    #[test]
    fn ajustes_del_entorno() {
        let aj = Ajustes::de(&|_| None);
        assert_eq!(
            aj,
            Ajustes {
                target_fps: 30.0,
                max_frames: 0,
                click_half: 70,
                bright_min: 120,
                cooldown: 12,
                dframes: 2,
                stabilize: false,
                stab_pad: 24,
                stab_min_resp: 0.05,
                radial: false,
                rad_sectors: 8,
                rad_min_sec: 4,
                rad_inner_max: 0.22,
                rad_min_pix: 40,
                rad_diag: false,
            }
        );
        let var = |k: &str| match k {
            "VOD_CLICK_HALF" => Some(" 50 ".to_string()),
            "VOD_CLICK_COOLDOWN" => Some("3.5".to_string()), // `int("3.5")` falla: por defecto
            "VOD_TARGET_FPS" => Some("15".to_string()),
            "VOD_CLICK_STABILIZE" => Some("2".to_string()),
            _ => None,
        };
        let aj = Ajustes::de(&var);
        assert_eq!((aj.click_half, aj.cooldown, aj.target_fps, aj.stabilize), (50, 12, 15.0, true));
    }

    #[test]
    fn punta_y_cortes_como_numpy() {
        let d = |clase| Deteccion { cx: 100.0, cy: 50.0, w: 20.0, h: 10.0, score: 0.9, clase };
        let f = |v: f64| v as f32;
        assert_eq!(punta(&d(0)), (90.0 + f(0.06) * 20.0, 45.0 + f(0.01) * 10.0));
        assert_eq!(punta(&d(1)), (90.0 + f(0.07) * 20.0, 45.0 + f(0.05) * 10.0));
        assert_eq!(punta(&d(3)), (90.0 + f(0.49) * 20.0, 45.0 + f(0.49) * 10.0));
        assert_eq!(punta(&d(7)), punta(&d(0)));
        assert_eq!(corte(2, 5, 10), (2, 5));
        assert_eq!(corte(8, 20, 10), (8, 10));
        assert_eq!(corte(0, -3, 10), (0, 7));
        assert_eq!(corte(5, 2, 10), (5, 5));
        assert_eq!(corte(-30, -20, 10), (0, 0));
        assert_eq!(filtro_muestras(1), None);
        assert_eq!(filtro_muestras(2).as_deref(), Some("select='not(mod(n+1\\,2))'"));
    }

    /// Fondo BGR `w × h` con textura gris (sin colores de clic).
    fn fondo(w: usize, h: usize) -> Vec<u8> {
        (0..w * h).flat_map(|i| {
            let v = ((i * 37 % 101) + 60) as u8;
            [v, v, v]
        }).collect()
    }

    /// Pinta un anillo BGR de radios `r0..r1` centrado en `(cx, cy)`.
    fn anillo(fr: &mut [u8], w: usize, cx: f64, cy: f64, r0: f64, r1: f64, bgr: [u8; 3]) {
        let h = fr.len() / 3 / w;
        for y in 0..h {
            for x in 0..w {
                let r = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
                if r >= r0 && r < r1 {
                    fr[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&bgr);
                }
            }
        }
    }

    const VERDE: [u8; 3] = [40, 220, 40];
    const ROJO: [u8; 3] = [30, 30, 230];

    #[test]
    fn clic_por_color_nuevo_junto_a_la_punta() {
        let (w, h) = (300, 200);
        let aj = Ajustes::de(&|_| None);
        let prev = fondo(w, h);
        let con = |bgr, r0, r1, cx: f64| {
            let mut f = prev.clone();
            anillo(&mut f, w, cx, 100.0, r0, r1, bgr);
            f
        };
        // Anillo verde de ~400 px a 30 px de la punta: mover (right_click),
        // en la punta.
        let f = con(VERDE, 15.0, 22.0, 180.0);
        assert_eq!(clic_tipo(&f, &prev, w, h, 150.7, 100.2, 4.0, 4.0, &aj), Some(("right_click", 150, 100, None)));
        // Rojo: atacar.
        let f = con(ROJO, 15.0, 22.0, 180.0);
        assert_eq!(clic_tipo(&f, &prev, w, h, 150.7, 100.2, 4.0, 4.0, &aj).map(|g| g.0), Some("left_click"));
        // Ya estaba en la referencia: nada nuevo.
        assert_eq!(clic_tipo(&f, &f, w, h, 150.7, 100.2, 4.0, 4.0, &aj), None);
        // Rojo antes y naranja ahora: el mismo grupo, no es nuevo.
        let naranja = con([20, 140, 240], 15.0, 22.0, 180.0);
        assert_eq!(clic_tipo(&naranja, &f, w, h, 150.7, 100.2, 4.0, 4.0, &aj), None);
        // Mancha pequeña (< 120 px).
        let f = con(VERDE, 3.0, 5.0, 180.0);
        assert_eq!(clic_tipo(&f, &prev, w, h, 150.7, 100.2, 4.0, 4.0, &aj), None);
        // Fuera del recuadro de ±70.
        let f = con(VERDE, 15.0, 22.0, 280.0);
        assert_eq!(clic_tipo(&f, &prev, w, h, 150.7, 100.2, 4.0, 4.0, &aj), None);
        // Tapado por la esquina del cursor (de -6 a ancho + 6).
        let f = con(VERDE, 0.0, 9.0, 165.0);
        assert!(clic_tipo(&f, &prev, w, h, 150.0, 100.0, 4.0, 4.0, &aj).is_some());
        assert_eq!(clic_tipo(&f, &prev, w, h, 150.0, 92.0, 40.0, 40.0, &aj), None);
        // Mitad roja y mitad verde en una mancha: gana la mayoría; empate,
        // mover.
        let mut f = prev.clone();
        anillo(&mut f, w, 180.0, 100.0, 15.0, 22.0, VERDE);
        for y in 0..h {
            for x in 180..w {
                if f[(y * w + x) * 3 + 1] == VERDE[1] {
                    f[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&ROJO);
                }
            }
        }
        assert_eq!(clic_tipo(&f, &prev, w, h, 150.0, 100.0, 4.0, 4.0, &aj).map(|g| g.0), Some("left_click"));
        // Junto al borde (recuadro recortado) sigue funcionando.
        let mut f = prev.clone();
        anillo(&mut f, w, 20.0, 20.0, 8.0, 14.0, VERDE);
        assert_eq!(clic_tipo(&f, &prev, w, h, 2.0, 1.0, 1.0, 1.0, &aj).map(|g| (g.0, g.1, g.2)), Some(("right_click", 2, 1)));
        // Diagnóstico radial: el centro del anillo, hueco y en todos los
        // sectores.
        let aj_r = Ajustes { radial: true, rad_diag: true, ..aj.clone() };
        let f = con(VERDE, 15.0, 22.0, 180.0);
        let g = clic_tipo(&f, &prev, w, h, 150.7, 100.2, 4.0, 4.0, &aj_r).unwrap();
        assert_eq!((g.0, g.1, g.2), ("right_click", 180, 100));
        assert_eq!(g.3.map(|d| d.0), Some(8));
        assert!(g.3.unwrap().1 <= 0.22);
        // Un cuadrado macizo no pasa el radial (centro lleno).
        let mut f = prev.clone();
        for y in 86..114 {
            for x in 171..199 {
                f[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&VERDE);
            }
        }
        assert_eq!(clic_tipo(&f, &prev, w, h, 150.7, 100.2, 4.0, 4.0, &aj_r), None);
        let aj_d = Ajustes { radial: false, ..aj_r };
        // Con el diagnóstico, el punto es el centro de la mancha aunque no pase.
        let g = clic_tipo(&f, &prev, w, h, 150.7, 100.2, 4.0, 4.0, &aj_d).unwrap();
        assert_eq!((g.1, g.2), (184, 99));
        assert!(g.3.unwrap().1 > 0.22);
    }

    #[test]
    fn eventos_con_referencia_y_enfriamiento() {
        let (w, h) = (300, 200);
        let aj = Ajustes { cooldown: 3, ..Ajustes::de(&|_| None) };
        let base = fondo(w, h);
        let mut verde = base.clone();
        anillo(&mut verde, w, 180.0, 100.0, 15.0, 22.0, VERDE);
        // Cursor de clase 0 cuya punta cae en (150, 100); otra peor y otra
        // que no es cursor (clase 4) con más confianza.
        let cur = Deteccion { cx: 150.0 + 10.0 - 0.06 * 20.0, cy: 100.0 + 10.0 - 0.01 * 20.0, w: 20.0, h: 20.0, score: 0.8, clase: 0 };
        let peor = Deteccion { cx: 10.0, cy: 10.0, score: 0.5, ..cur };
        let arco = Deteccion { cx: 250.0, cy: 20.0, score: 0.99, clase: 4, ..cur };
        let dets = [peor, cur, arco];
        let mut c = Clics::nuevo(&aj, w, h);
        let mut ev = Vec::new();
        // Sin cursor: nada, ni entra en el historial.
        assert!(c.paso(0.0, base.clone(), &[arco], &mut ev).is_some());
        assert!(ev.is_empty() && c.historial.is_empty());
        // Las dos primeras con cursor solo dejan `move` (no hay referencia a 2).
        c.paso(0.1, base.clone(), &dets, &mut ev);
        c.paso(0.2, verde.clone(), &dets, &mut ev);
        assert_eq!(ev.iter().map(|e| e.evt).collect::<Vec<_>>(), ["move", "move"]);
        assert_eq!((ev[0].x, ev[0].y), (150, 100));
        // La tercera compara con la primera (2 atrás): el verde es nuevo.
        c.paso(0.3, verde.clone(), &dets, &mut ev);
        assert_eq!(ev.last().unwrap(), &Evento { t: 0.3, x: 150, y: 100, evt: "right_click", diag: None });
        // Enfriamiento: 3 muestras sin clic aunque haya color nuevo.
        c.paso(0.4, base.clone(), &dets, &mut ev);
        c.paso(0.5, base.clone(), &dets, &mut ev);
        c.paso(0.6, verde.clone(), &dets, &mut ev); // desde = 3, ref = base: clic
        let clics: Vec<f64> = ev.iter().filter(|e| e.evt != "move").map(|e| e.t).collect();
        assert_eq!(clics, [0.3, 0.6]);
        c.paso(0.7, base.clone(), &dets, &mut ev);
        c.paso(0.8, verde.clone(), &dets, &mut ev); // desde = 2 < 3
        assert_eq!(ev.iter().filter(|e| e.evt != "move").count(), 2);
        // El historial guarda `dframes + 2`.
        assert_eq!(c.historial.len(), 4);
    }

    #[test]
    fn desplazamiento_estimado_y_compensado() {
        let (w, h) = (64, 48);
        // Textura pseudoaleatoria desplazada un número entero de píxeles.
        let tex = |x: i64, y: i64| ((x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663)).rem_euclid(251)) as u8;
        let img = |dx: i64, dy: i64| -> Vec<u8> {
            (0..w * h).flat_map(|i| {
                let v = tex((i % w) as i64 - dx, (i / w) as i64 - dy);
                [v, v, v]
            }).collect()
        };
        let (dx, dy, resp) = estimar_desplazamiento(&img(0, 0), &img(3, -2), w, h);
        // Lo que da `cv2.phaseCorrelate` con la ventana de Hann (OpenCV 4.13):
        // ((3.024101054381589, -1.875592406237466), 0.8545502425792316).
        assert!(
            (dx - 3.024101054381589).abs() < 1e-6 && (dy + 1.875592406237466).abs() < 1e-6 && (resp - 0.8545502425792316).abs() < 1e-6,
            "{dx} {dy} {resp}"
        );
        // Sin cambio: cero y respuesta alta.
        let (dx, dy, resp) = estimar_desplazamiento(&img(0, 0), &img(0, 0), w, h);
        assert!(dx.abs() < 1e-6 && dy.abs() < 1e-6 && resp > 0.9);
        // `desplazar` por un entero copia con el borde repetido.
        let a = img(0, 0);
        let b = crate::cv::desplazar(&a, w, h, 3, 3.0, -2.0);
        for y in 0..h {
            for x in 0..w {
                let (sx, sy) = ((x as i64 - 3).clamp(0, w as i64 - 1) as usize, (y as i64 + 2).clamp(0, h as i64 - 1) as usize);
                assert_eq!(b[(y * w + x) * 3], a[(sy * w + sx) * 3]);
            }
        }
        // Medio píxel: la media redondeada (lo que da cv2.warpAffine).
        let fila = [0u8, 100, 201, 50];
        assert_eq!(crate::cv::desplazar(&fila, 4, 1, 1, 0.5, 0.0), [0, 50, 151, 126]);
    }

    #[test]
    fn etiquetas_de_componentes() {
        let (w, h) = (6, 4);
        let m: Vec<bool> = "\
            ##..#.\
            .#..#.\
            ...##.\
            #....."
            .chars()
            .map(|c| c == '#')
            .collect();
        let (c, et) = crate::cv::componentes_etiquetas(&m, w, h);
        assert_eq!(c, crate::cv::componentes(&m, w, h));
        assert_eq!(c.iter().map(|c| c.area).collect::<Vec<_>>(), [3, 4, 1]);
        assert_eq!(et, [1, 1, 0, 0, 2, 0, 0, 1, 0, 0, 2, 0, 0, 0, 0, 2, 2, 0, 3, 0, 0, 0, 0, 0]);
    }

    /// Un vídeo `w × h` a `fps` de `n` fotogramas: tres campeones de fondo
    /// con ruido fijo y una cámara que se desplaza, un cursor que recorre la
    /// pantalla, y cada `fps` fotogramas un indicador de clic (verde, rojo,
    /// naranja o daltónico) que aparece en su punta durante unos fotogramas.
    fn video_clics(ffmpeg: &str, raiz: &Path, ruta: &Path, w: usize, h: usize, fps: usize, n: usize) {
        let e = h as f64 / 1440.0;
        let (cw, ind) = ((48.0 * 1.4 * e) as usize, (90.0 * e) as usize);
        // Posición del cursor (esquina) en el fotograma `n`.
        let cx = format!("({w}/2+{}*sin(n/{}))", w / 3, 0.37 * fps as f64);
        let cy = format!("({h}/2+{}*sin(n/{}))", h / 4, 0.29 * fps as f64);
        let tramos = |k0: usize| -> String {
            (0..n / fps / 4 + 1)
                .map(|j| {
                    let a = (4 * j + k0) * fps + fps / 2;
                    format!("between(n\\,{a}\\,{})", a + fps / 6)
                })
                .collect::<Vec<_>>()
                .join("+")
        };
        let filtro = format!(
            "[0][1][2]hstack=3,scale={bw}:{bh}:flags=neighbor,noise=alls=25:allf=u,\
             crop={w}:{h}:x='{px}*(1-cos(n/{pv}))':y='{py}*(1-cos(n/{pv2}))',format=rgba[bg];\
             [3]scale={cw}:-1[cur];\
             [4]scale={ind}:-1[g];[5]scale={ind}:-1[r];[6]scale={ind}:-1[o];[7]scale={ind}:-1[b];\
             [bg][g]overlay=x='{cx}-{m}':y='{cy}-{m}':enable='{t0}'[a];\
             [a][r]overlay=x='{cx}-{m}':y='{cy}-{m}':enable='{t1}'[b1];\
             [b1][o]overlay=x='{cx}-{m}':y='{cy}-{m}':enable='{t2}'[c];\
             [c][b]overlay=x='{cx}-{m}':y='{cy}-{m}':enable='{t3}'[d];\
             [d][cur]overlay=x='{cx}':y='{cy}',format=yuv420p",
            bw = w * 3 / 2,
            bh = h * 3 / 2,
            px = w / 4,
            py = h / 4,
            pv = 0.9 * fps as f64,
            pv2 = 1.3 * fps as f64,
            m = ind / 2,
            t0 = tramos(0),
            t1 = tramos(1),
            t2 = tramos(2),
            t3 = tramos(3),
        );
        let mut cmd = std::process::Command::new(ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "error", "-y"]);
        for img in [
            "public/champions/Ahri.png",
            "public/champions/Garen.png",
            "public/champions/Jinx.png",
            "assets/cursors/hand1.png",
            "assets/click_arrows/movement_indicator_green.png",
            "assets/click_arrows/movement_indicator_red.png",
            "assets/click_arrows/movement_indicator_orange.png",
            "assets/click_arrows/movement_indicator_colorblind.png",
        ] {
            cmd.args(["-framerate", &fps.to_string(), "-loop", "1", "-i"]).arg(raiz.join(img));
        }
        let st = cmd
            .args(["-filter_complex", &filtro, "-frames:v", &n.to_string(), "-r", &fps.to_string(), "-c:v", "libx264", "-crf", "16"])
            .arg(ruta)
            .status()
            .unwrap();
        assert!(st.success());
    }

    /// Analiza un vídeo de verdad, para comparar versiones y medir:
    /// `LR_YOLO_VIDEO`, `LR_YOLO_SALIDA`, `LR_ONNX_DLL` y `LR_FFMPEG`.
    #[test]
    fn cursor_de_un_video() {
        let var = |k: &str| std::env::var(k).ok();
        let (Some(video), Some(salida), Some(dll), Some(ffmpeg)) =
            (var("LR_YOLO_VIDEO"), var("LR_YOLO_SALIDA"), var("LR_ONNX_DLL"), var("LR_FFMPEG"))
        else {
            return;
        };
        crate::onnx::iniciar(Path::new(&dll)).unwrap();
        let modelo = var("LR_YOLO_MODELO").map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("models").join("cursor_multi_fp32.onnx"),
            Into::into,
        );
        let t0 = std::time::Instant::now();
        let r = analizar(
            &Entrada { ffmpeg: &ffmpeg, video: &video, modelo: &modelo, var: &var },
            &|| false,
            &mut |_| {},
            &mut |_| {},
            &mut |l| {
                if l.contains("HARDWARE") {
                    println!("{l}")
                }
            },
        )
        .unwrap();
        println!("{} eventos en {:.2} s", r.events.len(), t0.elapsed().as_secs_f64());
        std::fs::write(salida, json_python(&r)).unwrap();
    }

    /// Paridad del análisis entero con `yolo_backend.py` lanzado como lo
    /// lanzaba la app (`VOD_EP=cpu`, `VOD_RECT=1`, `video modelo 960 0.30 8
    /// 4`): mismo JSON, byte a byte, y tiempos de punta a punta. También con
    /// la estabilización y el diagnóstico radial encendidos. Pide
    /// `LR_ONNX_DLL`, `LR_PYTHON` y `LR_FFMPEG`.
    #[test]
    fn analisis_igual_que_python() {
        let var = |k: &str| std::env::var(k).ok();
        let (Some(dll), Some(python), Some(ffmpeg)) = (var("LR_ONNX_DLL"), var("LR_PYTHON"), var("LR_FFMPEG")) else {
            return;
        };
        crate::onnx::iniciar(Path::new(&dll)).unwrap();
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let modelo = raiz.join("models").join("cursor_multi_fp32.onnx");
        let dir = std::env::temp_dir().join(format!("lr_yolo_video_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let extra: &[(&str, &str)] = &[("VOD_CLICK_STABILIZE", "1"), ("VOD_CLICK_RAD_DIAG", "1"), ("VOD_CLICK_COOLDOWN", "4")];
        let casos: [(usize, usize, usize, usize, &[(&str, &str)]); 4] = [
            (2560, 1440, 60, 480, &[]),
            (1920, 1080, 30, 300, &[]),
            (1920, 1080, 30, 300, extra),
            (2560, 1440, 60, 200, &[("VOD_MAX_FRAMES", "151"), ("VOD_CLICK_RADIAL", "1")]),
        ];
        let mut fallos = Vec::new();
        for (w, h, fps, n, entorno) in casos {
            let video = dir.join(format!("c{w}x{h}_{fps}_{n}.mp4"));
            if !video.exists() {
                video_clics(&ffmpeg, &raiz, &video, w, h, fps, n);
            }
            let t0 = std::time::Instant::now();
            let mut cmd = std::process::Command::new(&python);
            cmd.env("PYTHONUNBUFFERED", "1").env("VOD_EP", "cpu").env("VOD_RECT", "1");
            for (k, v) in entorno {
                cmd.env(k, v);
            }
            let out = cmd
                .arg(raiz.join("python_scripts").join("yolo_backend.py"))
                .arg(&video)
                .arg(&modelo)
                .args(["960", "0.30", "8", "4"])
                .output()
                .unwrap();
            let t_py = t0.elapsed().as_secs_f64();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            let py = String::from_utf8(out.stdout).unwrap();
            let lineas_py: Vec<String> = String::from_utf8_lossy(&out.stderr)
                .lines()
                .filter(|l| l.starts_with('[') || l.starts_with("PROGRESS") || l.starts_with("Analizando"))
                .map(String::from)
                .collect();

            let t0 = std::time::Instant::now();
            let var_rs = |k: &str| entorno.iter().find(|(c, _)| *c == k).map(|(_, v)| v.to_string()).or_else(|| std::env::var(k).ok());
            let mut lineas = Vec::new();
            let mut pcts = Vec::new();
            let video_s = video.to_string_lossy().into_owned();
            let r = analizar(
                &Entrada { ffmpeg: &ffmpeg, video: &video_s, modelo: &modelo, var: &var_rs },
                &|| false,
                &mut |_| {},
                &mut |p| pcts.push(p),
                &mut |l| lineas.push(l),
            )
            .unwrap();
            let t_rs = t0.elapsed().as_secs_f64();
            let rs = json_python(&r);

            let clics = r.events.iter().filter(|e| e.evt != "move").count();
            println!(
                "{w}x{h}@{fps} {n} fotogramas {entorno:?}: {} eventos ({clics} clics), duración {}; JSON {}; Rust {t_rs:.2} s vs Python {t_py:.2} s",
                r.events.len(),
                r.duration,
                if rs == py.trim_end() { "idéntico" } else { "DISTINTO" }
            );
            if rs != py.trim_end() {
                let pyv: serde_json::Value = serde_json::from_str(&py).unwrap();
                let rsv: serde_json::Value = serde_json::from_str(&rs).unwrap();
                for k in ["duration", "width", "height"] {
                    if pyv[k] != rsv[k] {
                        println!("  {k}: Python {} vs Rust {}", pyv[k], rsv[k]);
                    }
                }
                let (pe, re) = (pyv["events"].as_array().unwrap(), rsv["events"].as_array().unwrap());
                println!("  eventos: Python {} vs Rust {}", pe.len(), re.len());
                let mut mostrados = 0;
                for i in 0..pe.len().max(re.len()) {
                    if pe.get(i) != re.get(i) && mostrados < 10 {
                        println!("  [{i}] Python {:?} vs Rust {:?}", pe.get(i), re.get(i));
                        mostrados += 1;
                    }
                }
                fallos.push(format!("{w}x{h} {entorno:?}"));
            }
            // Mismas líneas de avance que el script (sin las de su sesión).
            let pct_py: Vec<f64> =
                lineas_py.iter().filter_map(|l| l.strip_prefix("PROGRESS:")?.trim().parse().ok()).collect();
            println!("  avance: Python {pct_py:?}\n          Rust   {pcts:?}");
            let resto_py: Vec<&String> = lineas_py.iter().filter(|l| !l.starts_with("PROGRESS")).collect();
            let resto_rs: Vec<&String> = lineas.iter().collect();
            if resto_py != resto_rs {
                println!("  líneas: Python {resto_py:#?}\n          Rust   {resto_rs:#?}");
            }
        }
        // Parar: al empezar y a media lectura. El PID de ffmpeg se da y se
        // olvida (0) antes de esperarlo.
        let video_s = dir.join("c1920x1080_30_300.mp4").to_string_lossy().into_owned();
        let sin_entorno = |_: &str| None;
        for tras in [0usize, 5] {
            let llamadas = std::cell::Cell::new(0usize);
            let parar = || {
                llamadas.set(llamadas.get() + 1);
                llamadas.get() > tras
            };
            let mut pids = Vec::new();
            let r = analizar(
                &Entrada { ffmpeg: &ffmpeg, video: &video_s, modelo: &modelo, var: &sin_entorno },
                &parar,
                &mut |p| pids.push(p),
                &mut |_| {},
                &mut |_| {},
            );
            assert!(matches!(r, Err(Fallo::Parada)), "{r:?}");
            assert!(pids.len() == 2 && pids[0] != 0 && pids[1] == 0, "{pids:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(fallos.is_empty(), "JSON distinto en {fallos:?}");
    }
}
