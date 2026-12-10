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

// T5g-2 lo conecta al bucle de vídeo (eventos, clics y process_vod).
#![allow(dead_code)]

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
    modelo: Modelo,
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

impl Detector {
    /// Carga el modelo de `ruta` (antes, [`crate::onnx::iniciar`]).
    pub fn nuevo(ruta: &Path, imgsz: usize, conf: f64) -> Result<Self, String> {
        let modelo = crate::onnx::cargar(ruta)?;
        Ok(Detector { modelo, imgsz, conf: conf as f32, tw: imgsz, th: imgsz })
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

    /// `_preprocess`: el lote `(n, 3, th, tw)` de fotogramas BGR `w × h`, un
    /// hilo por fotograma.
    pub fn preparar(&self, frames: &[&[u8]], w: usize, h: usize) -> (Vec<f32>, Vec<Meta>) {
        let (tw, th) = (self.tw, self.th);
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

    /// `infer_prepared`: infiere un lote ya preparado y lo decodifica.
    pub fn inferir_preparado(&mut self, lote: &[f32], metas: &[Meta]) -> Result<Vec<Vec<Deteccion>>, String> {
        if metas.is_empty() {
            return Ok(Vec::new());
        }
        let forma = [metas.len(), 3, self.th, self.tw];
        let salidas = self.modelo.ejecutar(&forma, lote)?;
        let salida = salidas.first().ok_or("El modelo no devolvió nada")?;
        if salida.0.len() != 3 || salida.0[0] != metas.len() || salida.0[1] < 5 {
            return Err(format!("Salida inesperada del modelo: {:?}", salida.0));
        }
        Ok(decodificar(salida, metas, self.conf))
    }

    /// `detect`: prepara, infiere y decodifica una lista de fotogramas.
    pub fn detectar(&mut self, frames: &[&[u8]], w: usize, h: usize) -> Result<Vec<Vec<Deteccion>>, String> {
        let (lote, metas) = self.preparar(frames, w, h);
        self.inferir_preparado(&lote, &metas)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    /// Pide `LR_ONNX_DLL`, `LR_PYTHON` (el python-runtime) y `LR_FFMPEG`.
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
        let mut det = Detector::nuevo(&modelo, 960, 0.30).unwrap();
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
}
