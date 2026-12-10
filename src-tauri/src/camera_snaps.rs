//! Detección de saltos de cámara sobre el vídeo de una partida.
//!
//! Identifica los instantes en que la cámara teletransportó (una tecla de cámara
//! aliada) y extrae un fotograma de cada uno ([`analizar`], lo que antes hacía
//! `python_scripts/camera_snaps.py`). Con eso salen dos cosas:
//!
//!   * Métricas objetivas de cumplimiento (checks/min, hueco ciego más largo) que
//!     se pintan en el timeline junto al APM.
//!   * La biblioteca de imágenes que alimenta el drill de lectura rápida.
//!
//! A diferencia del muestreo en vivo, esto funciona sobre partidas ya grabadas,
//! incluidas las de antes de instalar el entrenamiento.

use crate::cv_analyzer::AnalyzerState;
use crate::minimap::Rect;
use crate::storage::{get_match_dir, load_match_by_id};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use tauri::{Emitter, Manager};

/// Margen alrededor de una muerte propia en el que los saltos de cámara se
/// descartan: al morir la cámara se mueve sola.
const DEATH_WINDOW_SECS: f64 = 6.0;

/// Un salto detectado, tal y como lo devuelve el script.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snap {
    pub t: f64,
    #[serde(default)]
    pub mad: f64,
    #[serde(default)]
    pub response: f64,
    /// Nombre del JPEG extraído dentro de `<carpeta_partida>/snaps/`, si se guardó.
    #[serde(default)]
    pub still: Option<String>,
    /// Dónde miraste, en coordenadas de mapa. Sólo lo saben las miradas que
    /// vienen de un clic de minimapa (`camera_input`): el detector por vídeo ve
    /// que la cámara saltó, no adónde.
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
}

/// Fichero que persiste el detalle por partida (el timeline solo necesita los
/// tiempos, pero el drill de lectura necesita saber qué imagen va con cada salto).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SnapReport {
    pub match_id: String,
    pub duration: f64,
    pub snaps: Vec<Snap>,
    pub stills_skipped: u32,
    /// Quién lo calculó: "input" (clics de minimapa) o el detector por vídeo.
    #[serde(default)]
    pub source: String,
    /// Versión del backfill por entrada que ya pasó por esta partida.
    ///
    /// 0 = ninguna (informe del detector por vídeo, o de la primera hornada).
    /// Es el marcador que hace que el barrido del arranque sea un no-op en el
    /// segundo lanzamiento: sin él había que abrir el metadata COMPLETO de cada
    /// partida —estela del ratón incluida, que es el campo grande— sólo para
    /// descubrir que no había nada que hacer.
    #[serde(default)]
    pub from_input_v: u32,
}

pub fn report_path(match_id: &str) -> PathBuf {
    get_match_dir(match_id).join("camera_snaps.json")
}

pub fn stills_dir(match_id: &str) -> PathBuf {
    get_match_dir(match_id).join("snaps")
}

pub fn load_report(match_id: &str) -> Option<SnapReport> {
    let content = std::fs::read_to_string(report_path(match_id)).ok()?;
    serde_json::from_str(&content).ok()
}

#[derive(Serialize)]
pub struct SnapAnalysisResult {
    pub success: bool,
    pub message: String,
    pub snaps: usize,
    pub stills: u32,
    /// Métricas derivadas, listas para pintar.
    pub per_minute: f64,
    pub longest_gap_secs: f64,
}

/// Analiza el vídeo de una partida y guarda tanto el informe detallado como los
/// tiempos en la metadata (para el timeline del reproductor).
#[tauri::command]
pub async fn analyze_camera_snaps(
    app: tauri::AppHandle,
    state: tauri::State<'_, AnalyzerState>,
    match_id: String,
) -> Result<SnapAnalysisResult, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/analyze_camera_snaps");
    // Compartimos el cerrojo con el analizador de VOD: los dos saturan la CPU y
    // lanzarlos a la vez solo consigue que ambos vayan lentos.
    if state.is_running.swap(true, Ordering::SeqCst) {
        return Ok(SnapAnalysisResult {
            success: false,
            message: "Another analysis is already running.".into(),
            snaps: 0,
            stills: 0,
            per_minute: 0.0,
            longest_gap_secs: 0.0,
        });
    }

    let finish = |state: &tauri::State<'_, AnalyzerState>| {
        state.is_running.store(false, Ordering::SeqCst);
        state.child_pid.store(0, Ordering::SeqCst);
    };

    let meta = match load_match_by_id(&match_id) {
        Some(m) => m,
        None => {
            finish(&state);
            return Err("Match not found.".into());
        }
    };
    if !std::path::Path::new(&meta.video_path).exists() {
        finish(&state);
        return Err(format!("Video file not found: {}", meta.video_path));
    }

    let ffmpeg = crate::proc::ffmpeg(&app);
    let out_dir = stills_dir(&match_id);
    let rect = crate::minimap::rect_de(&meta);
    let video = meta.video_path.clone();

    let _ = app.emit("snaps_progress", "Scanning for camera cuts…");
    state.cancel_requested.store(false, Ordering::SeqCst);

    // El PID que se guarda es el del ffmpeg que lee el vídeo: `cancel_vod` lo
    // mata y marca la cancelación, que también se mira en cada fotograma.
    let app_hilo = app.clone();
    let r = tokio::task::spawn_blocking(move || {
        let st = app_hilo.state::<AnalyzerState>();
        let parar = || st.cancel_requested.load(Ordering::SeqCst);
        let mut lanzado = |pid: u32| st.child_pid.store(pid, Ordering::SeqCst);
        let mut progreso = |pct: f64| {
            let _ = app_hilo.emit("snaps_progress_pct", pct);
        };
        let mut aviso = |linea: String| {
            let _ = app_hilo.emit("snaps_progress", linea);
        };
        let var = |k: &str| std::env::var(k).ok();
        analizar(
            &Entrada { ffmpeg: &ffmpeg, video: &video, stills: Some(&out_dir), rect, var: &var },
            &parar,
            &mut lanzado,
            &mut progreso,
            &mut aviso,
        )
    })
    .await;

    // Un pánico dentro llega como `Err` del `spawn_blocking`: el cerrojo se
    // suelta igual, para que el análisis no se quede "en marcha" para siempre.
    let parsed = match r {
        Ok(Ok(p)) => p,
        fallo => {
            match &fallo {
                Ok(Err(FalloSnaps::Error(e))) => log::warn!("camera_snaps: {e}"),
                Ok(Err(FalloSnaps::Parada)) => log::info!("camera_snaps: parado por el usuario"),
                Err(e) => log::error!("camera_snaps: pánico analizando {match_id}: {e}"),
                Ok(Ok(_)) => {}
            }
            finish(&state);
            let cancelled = state.cancel_requested.swap(false, Ordering::SeqCst);
            return Err(if cancelled {
                "Analysis cancelled.".into()
            } else {
                "Camera-cut detection failed. Check the console for details.".into()
            });
        }
    };

    let duration = if parsed.duration > 0.0 {
        parsed.duration
    } else {
        meta.game_duration
    };

    // Al morir la cámara se va sola al cadáver y luego a la base: son saltos reales
    // pero no los has provocado tú, así que contarlos inflaría la métrica.
    let deaths: Vec<f64> = meta
        .events
        .iter()
        .filter(|e| e.r#type == "ChampionKill" && e.subtype.as_deref() == Some("death"))
        .map(|e| e.time)
        .collect();
    let snaps: Vec<Snap> = parsed
        .snaps
        .into_iter()
        .map(|s| Snap { t: s.t, mad: s.mad, response: s.response, still: s.still, x: None, y: None })
        .filter(|s| !deaths.iter().any(|d| (s.t - d).abs() <= DEATH_WINDOW_SECS))
        .collect();

    let times: Vec<f64> = snaps.iter().map(|s| s.t).collect();
    let per_minute = if duration > 0.0 {
        times.len() as f64 / (duration / 60.0)
    } else {
        0.0
    };
    let longest_gap = longest_gap(&times, duration);

    let report = SnapReport {
        match_id: match_id.clone(),
        duration,
        snaps,
        stills_skipped: parsed.stills_skipped,
        source: "video".to_string(),
        // Este informe lo escribe el detector por VÍDEO: el barrido por entrada
        // (`camera_input`) no ha pasado por aquí y tiene que poder mejorarlo.
        from_input_v: 0,
    };
    if let Ok(json) = serde_json::to_string(&report) {
        let _ = crate::storage::escribir_atomico(&report_path(&match_id), json.as_bytes());
    }

    // El timeline solo necesita los tiempos: van en la metadata de la partida.
    // Por `modificar`: el análisis tarda minutos y `meta` es de antes de
    // empezarlo; guardarla tal cual borraría lo que se escribiera entretanto.
    let _ = crate::storage::modificar(&meta.id, |m| m.camera_snaps = times.clone());

    finish(&state);
    let _ = app.emit("snaps_progress", "Done.");

    Ok(SnapAnalysisResult {
        success: true,
        message: format!("{} camera repositions detected.", times.len()),
        snaps: times.len(),
        stills: parsed.stills_written,
        per_minute,
        longest_gap_secs: longest_gap,
    })
}

/// Mayor intervalo sin ningún salto, contando el tramo inicial y el final.
fn longest_gap(times: &[f64], duration: f64) -> f64 {
    let mut sorted = times.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut longest = 0.0_f64;
    let mut prev = 0.0_f64;
    for t in &sorted {
        longest = longest.max(t - prev);
        prev = *t;
    }
    if duration > prev {
        longest = longest.max(duration - prev);
    }
    longest
}

/// Un fotograma disponible para el drill de lectura rápida.
#[derive(Serialize, Clone)]
pub struct RecallFrame {
    pub match_id: String,
    pub t: f64,
    /// Ruta absoluta del JPEG (el frontend la sirve por el protocolo `stream`).
    pub path: String,
}

/// Reúne todos los fotogramas extraídos de todas las partidas ya analizadas.
#[tauri::command]
pub async fn list_recall_frames() -> Vec<RecallFrame> {
    let _medida = crate::medida::Tramo::nuevo("cmd/list_recall_frames");
    let mut out = Vec::new();
    for m in crate::storage::load_all_matches() {
        let Some(report) = load_report(&m.id) else {
            continue;
        };
        let dir = stills_dir(&m.id);
        for snap in &report.snaps {
            let Some(name) = &snap.still else { continue };
            let p = dir.join(name);
            if p.exists() {
                out.push(RecallFrame {
                    match_id: m.id.clone(),
                    t: snap.t,
                    path: p.to_string_lossy().to_string(),
                });
            }
        }
    }
    out
}

/// Métricas de cámara ya calculadas de una partida, si se analizó.
#[derive(Serialize)]
pub struct SnapSummary {
    pub match_id: String,
    pub analyzed: bool,
    pub snaps: usize,
    pub per_minute: f64,
    pub longest_gap_secs: f64,
    pub stills: usize,
}

/// Cuánto miraste cada carril y cuánto tiempo lo tuviste desatendido.
#[derive(Serialize)]
pub struct ZoneStat {
    /// "top", "mid" o "bot".
    pub key: String,
    pub looks: usize,
    pub per_minute: f64,
    /// El rato más largo sin mirar ESE carril, en segundos.
    pub longest_gap_secs: f64,
}

/// Una mirada con su carril, para pintarlas en la línea de tiempo.
#[derive(Serialize)]
pub struct CameraLook {
    /// Segundos de vídeo.
    pub t: f64,
    /// "top", "mid", "bot" — o `None` si miraste lejos de los tres (jungla
    /// profunda, base) o si la mirada no sabe adónde (tecla de cámara, VOD).
    pub lane: Option<String>,
}

/// Tus miradas en orden, cada una con el carril al que fue.
#[tauri::command]
pub async fn get_camera_looks(match_id: String) -> Vec<CameraLook> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_camera_looks");
    let Some(r) = load_report(&match_id) else {
        return Vec::new();
    };
    r.snaps
        .iter()
        .map(|s| CameraLook {
            t: s.t,
            lane: match (s.x, s.y) {
                (Some(x), Some(y)) => {
                    crate::gank::Lane::nearest_within(x, y, crate::camera_input::RADIO_CARRIL)
                        .map(|l| l.key().to_string())
                }
                _ => None,
            },
        })
        .collect()
}

/// Reparto de tus miradas por carril.
///
/// Sale de la posición del clic, así que sólo hay datos en las partidas grabadas
/// aquí; un VOD importado tiene saltos de cámara pero no sabe adónde miraste.
/// Devuelve vacío en ese caso, en vez de inventarse un reparto.
#[tauri::command]
pub async fn get_camera_zones(match_id: String) -> Vec<ZoneStat> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_camera_zones");
    match load_report(&match_id) {
        Some(r) => zonas_de(&r),
        None => Vec::new(),
    }
}

fn zonas_de(r: &SnapReport) -> Vec<ZoneStat> {
    let con_sitio: Vec<&Snap> = r.snaps.iter().filter(|s| s.x.is_some()).collect();
    if con_sitio.is_empty() {
        return Vec::new();
    }
    crate::gank::Lane::ALL
        .into_iter()
        .map(|lane| {
            let times: Vec<f64> = con_sitio
                .iter()
                .filter(|s| {
                    crate::gank::Lane::nearest_within(
                        s.x.unwrap_or(f64::NAN),
                        s.y.unwrap_or(f64::NAN),
                        crate::camera_input::RADIO_CARRIL,
                    ) == Some(lane)
                })
                .map(|s| s.t)
                .collect();
            ZoneStat {
                key: lane.key().to_string(),
                looks: times.len(),
                per_minute: if r.duration > 0.0 {
                    times.len() as f64 / (r.duration / 60.0)
                } else {
                    0.0
                },
                longest_gap_secs: longest_gap(&times, r.duration),
            }
        })
        .collect()
}

/// El carril que peor miras, mirando TODA la biblioteca.
///
/// Una partida suelta no dice nada: cualquiera puede desatender un carril media
/// partida y que sea la excepción. Lo que se puede llevar a la siguiente partida
/// es "esto te pasa siempre", y para eso hace falta contar en cuántas partidas
/// ese carril fue el peor.
#[derive(Serialize)]
pub struct BlindSpot {
    pub lane: String,
    /// Partidas con datos de miradas.
    pub games: usize,
    /// En cuántas de ellas ESE carril fue el más desatendido.
    pub games_worst: usize,
    /// Media de su hueco más largo, en segundos.
    pub avg_gap_secs: f64,
    /// El peor hueco que ha tenido, y en qué partida.
    pub worst_gap_secs: f64,
    pub worst_match_id: String,
}

/// El hueco ciego por carril de UNA partida, para pintar la tendencia.
#[derive(Serialize)]
pub struct ZoneHistoryRow {
    pub match_id: String,
    pub date: String,
    /// Hueco más largo sin mirar cada carril, en segundos: [top, mid, bot].
    pub gaps: [f64; 3],
    pub looks: [usize; 3],
}

/// Una fila por partida con miradas, de la más antigua a la más nueva.
///
/// `get_blind_spot` responde "¿cuál es mi punto ciego?"; esto responde la
/// pregunta que le sigue: "¿está mejorando?". La foto agregada no distingue
/// mejorar de empeorar.
/// El cálculo de [`get_camera_zone_history`], sin memo.
pub async fn calcular_camera_zone_history() -> Vec<ZoneHistoryRow> {
    let mut out: Vec<ZoneHistoryRow> = Vec::new();
    for m in crate::storage::load_all_matches() {
        if m.is_vod {
            continue;
        }
        let Some(r) = load_report(&m.id) else { continue };
        let zonas = zonas_de(&r);
        if zonas.is_empty() {
            continue;
        }
        let mut gaps = [0.0; 3];
        let mut looks = [0; 3];
        for z in &zonas {
            let i = match z.key.as_str() {
                "top" => 0,
                "mid" => 1,
                _ => 2,
            };
            gaps[i] = z.longest_gap_secs;
            looks[i] = z.looks;
        }
        out.push(ZoneHistoryRow { match_id: m.id, date: m.date, gaps, looks });
    }
    out.sort_by(|a, b| a.date.cmp(&b.date));
    out
}

/// Guardado en el índice (`crate::indice`): si la biblioteca no ha cambiado
/// desde la última vez, se devuelve sin recalcular.
#[tauri::command]
pub async fn get_camera_zone_history() -> Box<serde_json::value::RawValue> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_camera_zone_history");
    crate::indice::memo_async("camera_zone_history", calcular_camera_zone_history).await
}

/// El cálculo de [`get_blind_spot`], sin memo.
pub async fn calcular_blind_spot() -> Option<BlindSpot> {
    let mut peor_por_partida: Vec<(String, String, f64)> = Vec::new(); // (partida, carril, hueco)
    let mut huecos: std::collections::HashMap<String, Vec<f64>> = Default::default();
    let mut partidas = 0usize;

    for m in crate::storage::load_all_matches() {
        if m.is_vod {
            continue;
        }
        let Some(r) = load_report(&m.id) else { continue };
        let zonas = zonas_de(&r);
        if zonas.is_empty() {
            continue;
        }
        partidas += 1;
        for z in &zonas {
            huecos.entry(z.key.clone()).or_default().push(z.longest_gap_secs);
        }
        if let Some(peor) = zonas
            .iter()
            .max_by(|a, b| a.longest_gap_secs.total_cmp(&b.longest_gap_secs))
        {
            peor_por_partida.push((m.id.clone(), peor.key.clone(), peor.longest_gap_secs));
        }
    }
    if partidas == 0 {
        return None;
    }

    // El carril que más veces fue el peor. En empate, el de más hueco medio.
    let medio = |k: &str| {
        let v = huecos.get(k).cloned().unwrap_or_default();
        if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 }
    };
    let carril = crate::gank::Lane::ALL
        .into_iter()
        .map(|l| l.key().to_string())
        .max_by(|a, b| {
            let veces = |k: &String| peor_por_partida.iter().filter(|(_, c, _)| c == k).count();
            veces(a)
                .cmp(&veces(b))
                .then_with(|| medio(a).total_cmp(&medio(b)))
        })?;

    let (peor_id, peor_hueco) = peor_por_partida
        .iter()
        .filter(|(_, c, _)| *c == carril)
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(id, _, g)| (id.clone(), *g))
        .unwrap_or_default();

    Some(BlindSpot {
        games_worst: peor_por_partida.iter().filter(|(_, c, _)| *c == carril).count(),
        avg_gap_secs: medio(&carril),
        worst_gap_secs: peor_hueco,
        worst_match_id: peor_id,
        lane: carril,
        games: partidas,
    })
}

/// Guardado en el índice (`crate::indice`): si la biblioteca no ha cambiado
/// desde la última vez, se devuelve sin recalcular.
#[tauri::command]
pub async fn get_blind_spot() -> Box<serde_json::value::RawValue> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_blind_spot");
    crate::indice::memo_async("blind_spot", calcular_blind_spot).await
}

#[tauri::command]
pub async fn get_camera_snap_summary(match_id: String) -> SnapSummary {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_camera_snap_summary");
    match load_report(&match_id) {
        Some(r) => {
            let times: Vec<f64> = r.snaps.iter().map(|s| s.t).collect();
            SnapSummary {
                per_minute: if r.duration > 0.0 {
                    times.len() as f64 / (r.duration / 60.0)
                } else {
                    0.0
                },
                longest_gap_secs: longest_gap(&times, r.duration),
                snaps: times.len(),
                stills: r.snaps.iter().filter(|s| s.still.is_some()).count(),
                analyzed: true,
                match_id,
            }
        }
        None => SnapSummary {
            match_id,
            analyzed: false,
            snaps: 0,
            per_minute: 0.0,
            longest_gap_secs: 0.0,
            stills: 0,
        },
    }
}

// ------------------------------------------------------------ detector
//
// Lo que hacía `python_scripts/camera_snaps.py`, con los mismos umbrales, las
// mismas muestras y la misma aritmética de OpenCV (`crate::cv`). Un salto de
// cámara tiene que cumplir DOS cosas a la vez:
//
// 1. El rectángulo del viewport en el minimapa se teletransporta: los píxeles
//    blancos que *desaparecen* marcan de dónde venía y los que *aparecen*,
//    adonde fue. Restar así cancela el blanco estático del minimapa.
// 2. La vista del mundo se rompe: en un paneo suave la correlación de fase
//    encuentra UNA traslación y responde alto; en un salto se desploma.
//
// Con una sola de las dos el detector se equivoca mucho (los efectos de una
// pelea rompen la vista sin mover la cámara; con la cámara enganchada el
// minimapa se mueve solo por caminar).
//
// Dónde difiere del script:
// - Los fotogramas los descodifica el ffmpeg empaquetado (`crate::frames`) en
//   vez de `cv2.VideoCapture`, y sólo salen por la tubería las muestras
//   (`n % paso == 0`). Los índices y los tiempos (`n / fps`) son los mismos.
// - Los fps son los `avg_frame_rate` de la cabecera (los de OpenCV); el total
//   de fotogramas, el que ffmpeg dice haber descodificado (OpenCV lee
//   `nb_frames` del contenedor, que es lo mismo en un MP4 normal). El avance
//   intermedio se calcula con la duración de la cabecera.
// - La correlación de fase va en `f64` (`cv::fase_correlacion`): `response`
//   coincide con tolerancia, no bit a bit (S8).
// - Cada still lo saca otro ffmpeg que salta a su fotograma (`args_foto`) y
//   lo reduce y codifica él, no OpenCV/libjpeg: mismos nombres, fotogramas y
//   tamaño, otros bytes. Supone fps constantes, como los vídeos de la app.

/// Ajustes, todos por entorno con el prefijo `VOD_SNAP_` como en el script.
#[derive(Debug, Clone, PartialEq)]
struct Config {
    /// Muestras por segundo: el salto dura 1 fotograma, pero la
    /// discontinuidad entre dos muestras separadas 100 ms sigue siendo enorme.
    sample_fps: f64,
    /// Resolución de trabajo, minúscula a propósito: se busca un cambio global.
    work_w: i64,
    work_h: i64,
    /// Fuera la barra superior y el HUD inferior, que cambian por su cuenta.
    crop_top: f64,
    crop_bottom: f64,
    mad_thresh: f64,
    resp_thresh: f64,
    /// Recorte del minimapa `(x0, x1, y0, y1)` en fracciones del fotograma.
    mm: Rect,
    /// Salto mínimo del viewport, en fracción del ancho del minimapa.
    mm_jump: f64,
    /// Píxeles que como mínimo tienen que aparecer y desaparecer.
    mm_min_px: i64,
    use_minimap: bool,
    /// Dos muestras dentro de esta ventana son el mismo salto.
    min_gap: f64,
    stills: bool,
    still_offset: f64,
    still_width: i64,
    still_quality: i64,
    max_stills: i64,
}

impl Config {
    /// Los ajustes con `var` como entorno. `rect` es el recorte de la partida
    /// (el que el script recibía en `LR_MINIMAP_RECT`); si no vale, el fijo.
    fn de(var: &dyn Fn(&str) -> Option<String>, rect: Rect) -> Config {
        // `float(...)`, `int(...)` y el `_envb` del script: lo que no se
        // entiende es el valor por defecto.
        let f = |k: &str, d: f64| var(k).and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(d);
        let i = |k: &str, d: i64| var(k).and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(d);
        let b = |k: &str, d: bool| {
            var(k).map_or(d, |v| !matches!(v.trim().to_lowercase().as_str(), "0" | "" | "false" | "no" | "off"))
        };
        let mm = if crate::minimap::rect_valido(rect) { rect } else { crate::minimap::RECT_FIJO };
        Config {
            sample_fps: f("VOD_SNAP_FPS", 10.0),
            work_w: i("VOD_SNAP_W", 192),
            work_h: i("VOD_SNAP_H", 108),
            crop_top: f("VOD_SNAP_CROP_TOP", 0.06),
            crop_bottom: f("VOD_SNAP_CROP_BOTTOM", 0.24),
            mad_thresh: f("VOD_SNAP_MAD", 0.085),
            resp_thresh: f("VOD_SNAP_RESP", 0.30),
            mm: (
                f("VOD_SNAP_MM_X0", mm.0),
                f("VOD_SNAP_MM_X1", mm.1),
                f("VOD_SNAP_MM_Y0", mm.2),
                f("VOD_SNAP_MM_Y1", mm.3),
            ),
            mm_jump: f("VOD_SNAP_MM_JUMP", 0.12),
            mm_min_px: i("VOD_SNAP_MM_MIN_PX", 40),
            use_minimap: b("VOD_SNAP_USE_MINIMAP", true),
            min_gap: f("VOD_SNAP_MIN_GAP", 0.45),
            stills: b("VOD_SNAP_STILLS", true),
            still_offset: f("VOD_SNAP_STILL_OFFSET", 0.25),
            still_width: i("VOD_SNAP_STILL_W", 960),
            still_quality: i("VOD_SNAP_STILL_Q", 82),
            max_stills: i("VOD_SNAP_MAX_STILLS", 150),
        }
    }
}

/// `round(v, d)` de Python: redondeo decimal exacto, al par en el empate.
fn redondear(v: f64, d: usize) -> f64 {
    format!("{v:.d$}").parse().unwrap_or(v)
}

/// `[a, b)` de una dimensión de `n` como el slicing de numpy con índices
/// no negativos: recortado a `n`.
fn tramo(a: i64, b: i64, n: usize) -> (usize, usize) {
    let c = |v: i64| v.clamp(0, n as i64) as usize;
    (c(a), c(b).max(c(a)))
}

/// La máscara de píxeles casi blancos del minimapa (`w × h`, fila a fila).
#[derive(Debug, Clone, PartialEq)]
struct Mascara {
    w: usize,
    h: usize,
    px: Vec<bool>,
}

/// Lo que se guarda de cada muestra: la vista reducida en gris, la misma por
/// la ventana de Hann, y la máscara del minimapa.
struct Muestra {
    small: Vec<u8>,
    win: Vec<f32>,
    mm: Option<Mascara>,
}

/// `_prep`: recorta el HUD, pasa a gris, reduce (INTER_AREA) y aplica la
/// ventana de Hann. Sin ella los bordes del recorte dan un pico falso en la
/// correlación y todo parece un desplazamiento válido.
fn preparar(fr: &[u8], w: usize, h: usize, cfg: &Config, hann: &[f32]) -> (Vec<u8>, Vec<f32>) {
    let (mut y0, mut y1) = ((h as f64 * cfg.crop_top) as i64, (h as f64 * (1.0 - cfg.crop_bottom)) as i64);
    if y1 <= y0 {
        (y0, y1) = (0, h as i64);
    }
    let (mut y0, mut y1) = tramo(y0, y1, h);
    if y1 == y0 {
        (y0, y1) = (0, h);
    }
    let gris: Vec<u8> =
        fr[y0 * w * 3..y1 * w * 3].chunks_exact(3).map(|p| crate::cv::bgr_a_gris(p[0], p[1], p[2])).collect();
    let (ww, wh) = (cfg.work_w as usize, cfg.work_h as usize);
    let small = crate::cv::resize_area(&gris, w, y1 - y0, 1, ww, wh);
    let win = small.iter().zip(hann).map(|(&s, &k)| s as f32 * k).collect();
    (small, win)
}

/// `_minimap_mask`: `inRange(hsv, (0, 0, 205), (180, 45, 255))` del recorte
/// del minimapa. El borde del viewport es lo más blanco que hay ahí; el resto
/// es estático y se cancela al comparar dos muestras. `None` si está vacío.
fn mascara_minimapa(fr: &[u8], w: usize, h: usize, cfg: &Config) -> Option<Mascara> {
    let (y0, y1) = tramo((h as f64 * cfg.mm.2) as i64, (h as f64 * cfg.mm.3) as i64, h);
    let (x0, x1) = tramo((w as f64 * cfg.mm.0) as i64, (w as f64 * cfg.mm.1) as i64, w);
    if y1 == y0 || x1 == x0 {
        return None;
    }
    let rango = [([0, 0, 205], [180, 45, 255])];
    let mut px = Vec::with_capacity((y1 - y0) * (x1 - x0));
    for y in y0..y1 {
        // `clasificar` es `en_rango` de cada píxel, sin convertir los que
        // tienen V por debajo de 205 (casi todo el minimapa).
        px.extend(crate::cv::clasificar(&fr[(y * w + x0) * 3..(y * w + x1) * 3], &rango).iter().map(|&b| b != 0));
    }
    Some(Mascara { w: x1 - x0, h: y1 - y0, px })
}

fn muestra(fr: &[u8], w: usize, h: usize, cfg: &Config, hann: &[f32]) -> Muestra {
    let (small, win) = preparar(fr, w, h, cfg, hann);
    let mm = if cfg.use_minimap { mascara_minimapa(fr, w, h, cfg) } else { None };
    Muestra { small, win, mm }
}

/// `_viewport_jump`: distancia entre el centroide de lo que desapareció y el
/// de lo que apareció, en fracción del ancho del minimapa. `None` si no hay
/// señal suficiente.
fn salto_viewport(prev: Option<&Mascara>, cur: Option<&Mascara>, min_px: i64) -> Option<f64> {
    let (p, m) = (prev?, cur?);
    if (p.w, p.h) != (m.w, m.h) {
        return None;
    }
    // (cuenta, suma de x, suma de y): las sumas son enteras, así que la media
    // es la de numpy exacta.
    let (mut ido, mut vino) = ((0u64, 0u64, 0u64), (0u64, 0u64, 0u64));
    for (i, (&a, &b)) in p.px.iter().zip(&m.px).enumerate() {
        let (x, y) = ((i % m.w) as u64, (i / m.w) as u64);
        if a && !b {
            ido = (ido.0 + 1, ido.1 + x, ido.2 + y);
        } else if b && !a {
            vino = (vino.0 + 1, vino.1 + x, vino.2 + y);
        }
    }
    if (ido.0 as i64) < min_px || (vino.0 as i64) < min_px {
        return None;
    }
    let media = |s: u64, n: u64| s as f64 / n as f64;
    let d = (media(vino.1, vino.0) - media(ido.1, ido.0)).hypot(media(vino.2, vino.0) - media(ido.2, ido.0));
    Some(d / m.w.max(1) as f64)
}

/// Diferencia media absoluta entre dos vistas reducidas, entre 255.
fn mad(a: &[u8], b: &[u8]) -> f64 {
    let s: u64 = a.iter().zip(b).map(|(&x, &y)| x.abs_diff(y) as u64).sum();
    s as f64 / a.len() as f64 / 255.0
}

/// Un salto detectado, con las claves y el redondeo del script.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct SnapVideo {
    pub(crate) t: f64,
    pub(crate) mad: f64,
    pub(crate) response: f64,
    pub(crate) jump: Option<f64>,
    pub(crate) still: Option<String>,
}

/// Lo que imprimía el script, en su orden.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Deteccion {
    pub(crate) duration: f64,
    pub(crate) fps: f64,
    pub(crate) width: i64,
    pub(crate) height: i64,
    pub(crate) sampled_fps: f64,
    pub(crate) snaps: Vec<SnapVideo>,
    pub(crate) stills_written: u32,
    pub(crate) stills_skipped: u32,
    /// Cortes que rompieron la vista del mundo pero NO movieron la cámara.
    pub(crate) rejected_vfx: u32,
}

/// La decisión muestra a muestra.
struct Detector<'a> {
    cfg: &'a Config,
    prev: Option<Muestra>,
    snaps: Vec<SnapVideo>,
    rejected_vfx: u32,
    last_snap_t: f64,
}

impl<'a> Detector<'a> {
    fn nuevo(cfg: &'a Config) -> Self {
        Detector { cfg, prev: None, snaps: Vec::new(), rejected_vfx: 0, last_snap_t: -1e9 }
    }

    /// La muestra del instante `t`. `true` si es un salto (el último de
    /// `snaps`).
    fn paso(&mut self, t: f64, m: Muestra) -> bool {
        let cfg = self.cfg;
        let mut nuevo = false;
        if let Some(p) = &self.prev {
            let mad = mad(&p.small, &m.small);
            // Escena prácticamente idéntica: la correlación sería ruido.
            if mad >= cfg.mad_thresh {
                let (ww, wh) = (cfg.work_w as usize, cfg.work_h as usize);
                let (_, response) = crate::cv::fase_correlacion(&p.win, &m.win, ww, wh, None);
                if response < cfg.resp_thresh && (t - self.last_snap_t) >= cfg.min_gap {
                    // La vista se ha roto, pero eso también lo hace un ulti:
                    // sólo es un salto si además el viewport se fue a otra parte.
                    let jump =
                        if cfg.use_minimap { salto_viewport(p.mm.as_ref(), m.mm.as_ref(), cfg.mm_min_px) } else { None };
                    if cfg.use_minimap && jump.is_none_or(|j| j < cfg.mm_jump) {
                        self.rejected_vfx += 1;
                    } else {
                        self.last_snap_t = t;
                        self.snaps.push(SnapVideo {
                            t: redondear(t, 3),
                            mad: redondear(mad, 4),
                            response: redondear(response, 4),
                            jump: jump.map(|j| redondear(j, 4)),
                            still: None,
                        });
                        nuevo = true;
                    }
                }
            }
        }
        self.prev = Some(m);
        nuevo
    }
}

/// El filtro que deja pasar sólo las muestras (`n % paso == 0`); ninguno si
/// pasan todas.
fn filtro_muestras(paso: usize) -> Option<String> {
    (paso > 1).then(|| format!("select='not(mod(n\\,{paso}))'"))
}

/// Los fps de OpenCV (`avg_frame_rate`) en la salida de `ffmpeg -i ...`
/// (`-loglevel verbose`, con un fotograma descodificado). La cabecera los da
/// con dos decimales (`59.94 fps`); el grafo de filtros, como fracción
/// (`fr:60000/1001`), que se prefiere si es el mismo número.
fn fps_de_cabecera(texto: &str) -> Option<f64> {
    let cabecera = texto
        .lines()
        .find(|l| l.contains("Stream #") && l.contains("Video:"))
        .and_then(|l| l.split(',').find_map(|c| c.trim().strip_suffix(" fps")?.trim().parse::<f64>().ok()));
    let grafo = texto.lines().find_map(|l| {
        let resto = &l[l.find(" fr:")? + 4..];
        let (n, d) = resto.split_whitespace().next()?.split_once('/')?;
        let (n, d) = (n.parse::<f64>().ok()?, d.parse::<f64>().ok()?);
        (d > 0.0).then(|| n / d)
    });
    match (cabecera, grafo) {
        (Some(c), Some(g)) if (g - c).abs() < 0.006 => Some(g),
        (Some(c), _) => Some(c),
        (None, g) => g,
    }
}

fn fps_del_video(ffmpeg: &str, video: &str) -> Option<f64> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "verbose", "-i", video, "-map", "0:v:0", "-frames:v", "1", "-f", "null", "-"]);
    let out = crate::proc::hide_console(&mut cmd).stdin(Stdio::null()).output().ok()?;
    fps_de_cabecera(&String::from_utf8_lossy(&out.stderr))
}

/// Los fotogramas que ffmpeg dice haber descodificado del vídeo.
fn descodificados(linea: &str) -> Option<u64> {
    if !linea.contains("(video)") {
        return None;
    }
    let antes = &linea[..linea.find(" frames decoded")?];
    antes.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// `cv2.imwrite(.., [IMWRITE_JPEG_QUALITY, q])` traducido a la escala de
/// ffmpeg (`-q:v`, 2 la mejor y 31 la peor). Aproximada: no es libjpeg.
fn q_ffmpeg(calidad: i64) -> i64 {
    (2 + (100 - calidad.clamp(0, 100)) / 8).clamp(2, 31)
}

/// Cuántos stills se sacan a la vez mientras sigue la lectura.
const FOTOS_A_LA_VEZ: usize = 2;

/// Los argumentos de ffmpeg que guardan en `ruta` el fotograma `n` de `video`
/// como JPEG, reducido a `tam` (INTER_AREA en el script; aquí `flags=area`)
/// si se pide.
///
/// Salta a medio fotograma antes de `n / fps` y se queda con el primero que
/// sale: con la búsqueda exacta (la de por defecto) es el fotograma `n`
/// contando desde el principio, como lo cuenta `cv2.VideoCapture`, en un
/// vídeo de fps constantes (los de la app).
fn args_foto(video: &str, n: usize, fps: f64, tam: Option<(usize, usize)>, calidad: i64, ruta: &Path) -> Vec<std::ffi::OsString> {
    let mut a: Vec<std::ffi::OsString> = ["-hide_banner", "-loglevel", "error", "-ss"].map(Into::into).into();
    a.push(format!("{:.6}", (n as f64 - 0.5) / fps).into());
    a.extend(["-i", video, "-map", "0:v:0", "-frames:v", "1", "-an", "-sn", "-dn"].map(Into::into));
    if let Some((ow, oh)) = tam {
        a.extend(["-vf".into(), format!("scale={ow}:{oh}:flags=area").into()]);
    }
    a.extend(["-c:v", "mjpeg", "-q:v"].map(Into::into));
    a.push(q_ffmpeg(calidad).to_string().into());
    a.extend(["-pix_fmt", "yuvj420p", "-update", "1", "-y"].map(Into::into));
    a.push(ruta.as_os_str().to_owned());
    a
}

/// Un still en marcha: el ffmpeg que guarda el fotograma `n` del salto `si`.
struct Foto {
    si: usize,
    n: usize,
    hijo: Option<Child>,
}

impl Foto {
    fn lanzar(ffmpeg: &str, args: Vec<std::ffi::OsString>, si: usize, n: usize) -> Foto {
        let mut cmd = Command::new(ffmpeg);
        cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let hijo = crate::proc::hide_console(&mut cmd)
            .spawn()
            .map_err(|err| log::warn!("camera_snaps: no se pudo lanzar ffmpeg para un still: {err}"))
            .ok();
        Foto { si, n, hijo }
    }

    /// Espera a que acabe: `(salto, fotograma, si terminó bien)`.
    fn esperar(mut self) -> (usize, usize, bool) {
        let ok = self.hijo.take().is_some_and(|mut h| h.wait().is_ok_and(|s| s.success()));
        (self.si, self.n, ok)
    }

    /// Lo corta (al parar o fallar la lectura).
    fn matar(mut self) {
        if let Some(mut h) = self.hijo.take() {
            let _ = h.kill();
            let _ = h.wait();
        }
    }
}

/// Lo que necesita [`analizar`].
pub(crate) struct Entrada<'a> {
    pub(crate) ffmpeg: &'a str,
    pub(crate) video: &'a str,
    /// Dónde guardar los stills (`snap_NNNN.jpg`); sin él, no se guardan.
    pub(crate) stills: Option<&'a Path>,
    /// El recorte del minimapa de la partida.
    pub(crate) rect: Rect,
    /// El entorno (`VOD_SNAP_*`).
    pub(crate) var: &'a dyn Fn(&str) -> Option<String>,
}

#[derive(Debug)]
pub(crate) enum FalloSnaps {
    /// Se pidió parar.
    Parada,
    Error(String),
}

/// Detecta los saltos de cámara de un vídeo, como `camera_snaps.py`.
///
/// - `progreso` recibe lo que el script escribía como `PROGRESS:<pct>` y
///   `aviso` el resto de sus líneas de stderr.
/// - `parar` se mira en cada fotograma; `lanzado` recibe el PID del ffmpeg
///   que lee el vídeo (matarlo corta la lectura) y 0 antes de esperarlo.
pub(crate) fn analizar(
    e: &Entrada,
    parar: &dyn Fn() -> bool,
    lanzado: &mut dyn FnMut(u32),
    progreso: &mut dyn FnMut(f64),
    aviso: &mut dyn FnMut(String),
) -> Result<Deteccion, FalloSnaps> {
    let cfg = Config::de(e.var, e.rect);
    // Las dos consultas a la cabecera van a la vez: cada una es un ffmpeg.
    let (info, fps) = std::thread::scope(|s| {
        let fps = s.spawn(|| fps_del_video(e.ffmpeg, e.video));
        (crate::proc::video_info(e.ffmpeg, e.video), fps.join().ok().flatten())
    });
    let (w, h, dur) = info.ok_or_else(|| FalloSnaps::Error("No se pudo abrir el vídeo".into()))?;
    let (w, h) = (w as usize, h as usize);
    let fps = match fps {
        Some(f) if f > 0.0 && f <= 1000.0 => f,
        _ => 30.0,
    };
    let total_estimado = dur.map_or(0, |d| (d * fps + 0.5).floor() as i64);
    let paso = ((fps / cfg.sample_fps.max(1.0)).round_ties_even() as i64).max(1) as usize;
    let desfase = ((cfg.still_offset * fps).round_ties_even() as i64).max(1) as usize;
    aviso(format!(
        "[HARDWARE] camera_snaps: {w}x{h} @ {fps:.1}fps, muestreo 1/{paso} ({:.1} fps efectivos)",
        fps / paso as f64
    ));
    if cfg.work_w < 2 || cfg.work_h < 2 {
        return Err(FalloSnaps::Error(format!("resolución de trabajo no válida ({}x{})", cfg.work_w, cfg.work_h)));
    }
    let hann = crate::cv::ventana_hann(cfg.work_w as usize, cfg.work_h as usize);
    let dir = e.stills.filter(|_| cfg.stills);
    if let Some(d) = dir {
        std::fs::create_dir_all(d).map_err(|err| FalloSnaps::Error(format!("creando {}: {err}", d.display())))?;
    }

    let filtro = filtro_muestras(paso);
    let peticion = crate::frames::Peticion {
        video: e.video,
        // `verbose` para la cuenta final de fotogramas descodificados.
        loglevel: "verbose",
        entrada: &[],
        filtro: filtro.as_deref(),
        salida: &["-fps_mode", "passthrough", "-an", "-sn", "-dn"],
        pixel: crate::frames::Pixel::Bgr24,
        ancho: w,
        alto: h,
    };
    let cuenta = std::sync::Arc::new(std::sync::Mutex::new(None::<u64>));
    let cuenta_hilo = cuenta.clone();
    let mut lector = crate::frames::Lector::lanzar(e.ffmpeg, &peticion, move |linea| {
        if let Some(n) = descodificados(&String::from_utf8_lossy(linea)) {
            if let Ok(mut c) = cuenta_hilo.lock() {
                *c = Some(n);
            }
        }
    })
    .map_err(|err| FalloSnaps::Error(format!("no se pudo lanzar ffmpeg: {err}")))?;
    if let Some(pid) = lector.id() {
        lanzado(pid);
    }

    // El still de un salto es el fotograma `desfase` después de su muestra
    // (como `pending` en el script). No sale por la tubería: pasar a ella un
    // fotograma entero por muestra sólo para guardar unos pocos costaba más
    // que todo lo demás. Lo saca otro ffmpeg que salta a él mientras sigue
    // la lectura; sus bytes no son los de libjpeg, pero el fotograma, el
    // tamaño y el nombre son los del script.
    let tam_still = (w as i64 > cfg.still_width).then(|| {
        let escala = cfg.still_width as f64 / w as f64;
        (cfg.still_width as usize, (h as f64 * escala) as usize)
    });
    let mut det = Detector::nuevo(&cfg);
    let mut fotos: std::collections::VecDeque<Foto> = Default::default();
    // (salto, fotograma, si se guardó) de los stills ya terminados, y
    // (salto, fotograma) de los que no caben por `max_stills`.
    let mut hechas: Vec<(usize, usize, bool)> = Vec::new();
    let mut sin_sitio: Vec<(usize, usize)> = Vec::new();
    let mut ultimo: Option<usize> = None;
    let mut ultimo_pct = -1.0;
    let mut k = 0;
    // Preparar una muestra (recortar, gris, reducir y la máscara del minimapa)
    // es lo caro y no depende de las demás: cada una se prepara en su hilo
    // mientras se siguen leyendo fotogramas, con `hilos` a la vez como mucho.
    // Las decisiones se toman después en el orden del vídeo, como en el
    // script, así que salen las mismas.
    let hilos = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8);
    let leido = std::thread::scope(|s| {
        let (cfg, hann) = (&cfg, &hann);
        let mut decidir = |idx: usize, m: Muestra| {
            let t = idx as f64 / fps;
            if det.paso(t, m) {
                if let Some(d) = dir {
                    let (si, n) = (det.snaps.len() - 1, idx + desfase);
                    // El script deja de escribir al llegar a `max_stills`:
                    // si todos salen bien, son los primeros.
                    if (si as i64) < cfg.max_stills {
                        if fotos.len() >= FOTOS_A_LA_VEZ {
                            hechas.extend(fotos.pop_front().map(Foto::esperar));
                        }
                        let ruta = d.join(format!("snap_{si:04}.jpg"));
                        let args = args_foto(e.video, n, fps, tam_still, cfg.still_quality, &ruta);
                        fotos.push_back(Foto::lanzar(e.ffmpeg, args, si, n));
                    } else {
                        sin_sitio.push((si, n));
                    }
                }
            }
            if total_estimado > 0 {
                let pct = idx as f64 / total_estimado as f64 * 100.0;
                if pct - ultimo_pct >= 1.0 {
                    ultimo_pct = pct;
                    progreso(format!("{pct:.1}").parse().unwrap_or(pct));
                }
            }
        };
        // Las muestras leídas y aún sin decidir, en orden, cada una en su hilo.
        let mut cola = std::collections::VecDeque::new();
        let mut libres: Vec<Vec<u8>> = Vec::new();
        loop {
            if parar() {
                return Err(FalloSnaps::Parada);
            }
            let mut buf = libres.pop().unwrap_or_default();
            let fin = match lector.siguiente(&mut buf) {
                Ok(true) => false,
                Ok(false) => true,
                Err(err) => return Err(FalloSnaps::Error(format!("leyendo fotogramas: {err}"))),
            };
            if !fin {
                let idx = k * paso;
                k += 1;
                ultimo = Some(idx);
                let hilo = s.spawn(move || {
                    let m = muestra(&buf, w, h, cfg, hann);
                    (buf, m)
                });
                cola.push_back((idx, hilo));
            }
            // Se decide lo más antiguo mientras haya demasiadas en marcha (o
            // todo, al acabar el vídeo).
            while cola.len() >= hilos || (fin && !cola.is_empty()) {
                let Some((idx, hilo)) = cola.pop_front() else { break };
                let (buf, m) = hilo.join().map_err(|_| FalloSnaps::Error("pánico preparando una muestra".into()))?;
                decidir(idx, m);
                libres.push(buf);
            }
            if fin {
                return Ok(());
            }
        }
    });

    // Antes de esperar a ffmpeg se olvida su PID: en cuanto termine, Windows
    // puede dárselo a otro proceso y una cancelación tardía lo mataría.
    // También al cortar a medias, antes de que `Drop` lo mate y lo espere.
    lanzado(0);
    if let Err(err) = leido {
        drop(lector);
        fotos.into_iter().for_each(Foto::matar);
        return Err(err);
    }
    let estado = lector.terminar();
    hechas.extend(fotos.into_iter().map(Foto::esperar));
    if parar() {
        return Err(FalloSnaps::Parada);
    }
    // Como `cv2.VideoCapture`: un vídeo que se rompe a medias se da por
    // acabado ahí; uno del que no sale nada no se pudo abrir.
    match estado {
        Ok(s) if s.success() => {}
        otro if k == 0 => return Err(FalloSnaps::Error(format!("ffmpeg no leyó ningún fotograma ({otro:?})"))),
        otro => log::warn!("camera_snaps: ffmpeg terminó mal ({otro:?}); se usa lo leído"),
    }

    let total = cuenta.lock().ok().and_then(|c| *c).or(ultimo.map(|i| i as u64 + 1)).unwrap_or(0);
    // Un still cuenta si su fotograma existe (el script sólo llega a los que
    // hay) y llegó al disco; los que no cabían, si su fotograma existe.
    let existe = |n: usize| (n as u64) < total;
    let mut escritos = 0u32;
    if let Some(d) = dir {
        for (si, n, ok) in hechas {
            let nombre = format!("snap_{si:04}.jpg");
            if ok && existe(n) && d.join(&nombre).is_file() {
                det.snaps[si].still = Some(nombre);
                escritos += 1;
            }
        }
    }
    let omitidos = sin_sitio.iter().filter(|(_, n)| existe(*n)).count() as u32;
    let duracion = total as f64 / fps;
    if omitidos > 0 {
        aviso(format!(
            "[HARDWARE] camera_snaps: {omitidos} stills omitidos (tope VOD_SNAP_MAX_STILLS={})",
            cfg.max_stills
        ));
    }
    Ok(Deteccion {
        duration: redondear(duracion, 3),
        fps: redondear(fps, 3),
        width: w as i64,
        height: h as i64,
        sampled_fps: redondear(fps / paso as f64, 2),
        snaps: det.snaps,
        stills_written: escritos,
        stills_skipped: omitidos,
        rejected_vfx: det.rejected_vfx,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hueco_incluye_el_tramo_final() {
        assert_eq!(longest_gap(&[60.0, 90.0], 300.0), 210.0);
        assert_eq!(longest_gap(&[], 300.0), 300.0);
        // El tramo inicial también cuenta.
        assert_eq!(longest_gap(&[200.0, 210.0], 220.0), 200.0);
    }

    #[test]
    fn hueco_ordena_los_tiempos() {
        // Aunque lleguen desordenados, el resultado es el mismo.
        assert_eq!(longest_gap(&[90.0, 60.0], 300.0), 210.0);
    }

    // ------------------------------------------------------------ detector

    const W: usize = 640;
    const H: usize = 360;

    fn sin_entorno(_: &str) -> Option<String> {
        None
    }

    /// Un mundo de bloques de 8 px con grises pseudoaleatorios por debajo del
    /// blanco del minimapa (V < 205).
    fn textura(x: i64, y: i64) -> u8 {
        let (bx, by) = (x.div_euclid(8) as u64, y.div_euclid(8) as u64);
        let v = (bx.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ by.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).wrapping_mul(0x1656_67B1_9E37_79F9);
        ((v >> 40) % 180) as u8
    }

    /// La vista del mundo desde `(ox, oy)` con el minimapa del recorte fijo
    /// encima: fondo oscuro y el viewport (30×20, 2 px de borde blanco) en
    /// `cam` dentro del recorte.
    fn fotograma(ox: i64, oy: i64, cam: (usize, usize)) -> Vec<u8> {
        let mut f = vec![0u8; W * H * 3];
        for y in 0..H {
            for x in 0..W {
                // Gris: con canales que se compensan (p. ej. B = v, R = 180 - v)
                // la vista en gris casi no tiene contraste y ni el script ve
                // el salto (MAD 0,02 < 0,085).
                let v = textura(x as i64 + ox, y as i64 + oy);
                f[(y * W + x) * 3..(y * W + x) * 3 + 3].copy_from_slice(&[v, v, v]);
            }
        }
        let r = crate::minimap::RECT_FIJO;
        let (x0, x1) = ((W as f64 * r.0) as usize, (W as f64 * r.1) as usize);
        let (y0, y1) = ((H as f64 * r.2) as usize, (H as f64 * r.3) as usize);
        for y in y0..y1 {
            for x in x0..x1 {
                let (dx, dy) = (x - x0, y - y0);
                let dentro = (cam.0..cam.0 + 30).contains(&dx) && (cam.1..cam.1 + 20).contains(&dy);
                let borde = dentro && (dx < cam.0 + 2 || dx >= cam.0 + 28 || dy < cam.1 + 2 || dy >= cam.1 + 18);
                let p = if borde { [255, 255, 255] } else { [30, 25, 20] };
                f[(y * W + x) * 3..(y * W + x) * 3 + 3].copy_from_slice(&p);
            }
        }
        f
    }

    /// Pasa una secuencia `(t, ox, oy, cam)` por el detector.
    fn detectar(cfg: &Config, sec: &[(f64, i64, i64, (usize, usize))]) -> (Vec<SnapVideo>, u32) {
        let hann = crate::cv::ventana_hann(cfg.work_w as usize, cfg.work_h as usize);
        let mut d = Detector::nuevo(cfg);
        for &(t, ox, oy, cam) in sec {
            d.paso(t, muestra(&fotograma(ox, oy, cam), W, H, cfg, &hann));
        }
        (d.snaps, d.rejected_vfx)
    }

    /// Un paneo suave cada 0,1 s (6 px de mundo y 1 px de viewport).
    fn paneo(desde: f64, n: usize, o: (i64, i64), cam: (usize, usize)) -> Vec<(f64, i64, i64, (usize, usize))> {
        (0..n).map(|i| (desde + i as f64 * 0.1, o.0 + 6 * i as i64, o.1 + 3 * i as i64, (cam.0 + i, cam.1))).collect()
    }

    #[test]
    fn un_paneo_no_es_un_salto() {
        let cfg = Config::de(&sin_entorno, crate::minimap::RECT_FIJO);
        let (snaps, rechazados) = detectar(&cfg, &paneo(0.0, 10, (0, 0), (5, 5)));
        assert!(snaps.is_empty() && rechazados == 0, "{snaps:?} {rechazados}");
    }

    #[test]
    fn un_salto_con_el_viewport_es_un_salto() {
        let cfg = Config::de(&sin_entorno, crate::minimap::RECT_FIJO);
        let mut sec = paneo(0.0, 5, (0, 0), (5, 5));
        // La vista salta 3000 px y el viewport se va 85 px en cada eje.
        sec.extend(paneo(0.5, 5, (3000, 2000), (90, 90)));
        let (snaps, rechazados) = detectar(&cfg, &sec);
        assert_eq!(rechazados, 0);
        assert_eq!(snaps.len(), 1, "{snaps:?}");
        let s = &snaps[0];
        assert_eq!(s.t, 0.5);
        // Lo que se fue y lo que vino no se solapan: el centroide se mueve
        // (85 - 4 + 4, 85): los dos marcos son iguales salvo el paso del
        // paneo (el viewport de la muestra 4 está en x = 9).
        let ancho = (W as f64 * 0.995) as usize - (W as f64 * 0.787) as usize;
        assert_eq!(s.jump, Some(redondear((81.0f64).hypot(85.0) / ancho as f64, 4)));
        assert!(s.mad >= cfg.mad_thresh && s.response < cfg.resp_thresh, "{s:?}");
        // Lo que da `camera_snaps.py` (cv2) sobre los mismos fotogramas: el
        // MAD es exacto; la respuesta, con la tolerancia de S8.
        assert_eq!(s.mad, 0.1996);
        assert!((s.response - 0.044).abs() <= 1e-4, "{s:?}");
        assert_eq!(s.still, None);
        // Redondeo del script: t a 3 decimales, el resto a 4.
        for v in [s.mad, s.response] {
            assert_eq!(v, redondear(v, 4));
        }
    }

    #[test]
    fn sin_mover_el_viewport_es_un_efecto() {
        let cfg = Config::de(&sin_entorno, crate::minimap::RECT_FIJO);
        let mut sec = paneo(0.0, 5, (0, 0), (5, 5));
        sec.extend(paneo(0.5, 5, (3000, 2000), (9, 5)));
        let (snaps, rechazados) = detectar(&cfg, &sec);
        assert!(snaps.is_empty(), "{snaps:?}");
        assert_eq!(rechazados, 1);
    }

    #[test]
    fn dos_saltos_seguidos_son_uno() {
        let cfg = Config::de(&sin_entorno, crate::minimap::RECT_FIJO);
        let mut sec = paneo(0.0, 3, (0, 0), (5, 5));
        sec.extend(paneo(0.3, 1, (3000, 2000), (90, 90)));
        // 0,1 s después, otro salto: dentro de `min_gap`, ni salto ni efecto.
        sec.extend(paneo(0.4, 1, (-4000, 500), (5, 90)));
        // Pasado `min_gap`, otro salto cuenta.
        sec.extend(paneo(0.5, 4, (-4000, 500), (5, 90)));
        sec.extend(paneo(0.9, 1, (8000, -3000), (90, 5)));
        let (snaps, rechazados) = detectar(&cfg, &sec);
        assert_eq!(snaps.iter().map(|s| s.t).collect::<Vec<_>>(), [0.3, 0.9]);
        assert_eq!(rechazados, 0);
    }

    #[test]
    fn sin_minimapa_no_hay_jump() {
        let var = |k: &str| (k == "VOD_SNAP_USE_MINIMAP").then(|| "off".to_string());
        let cfg = Config::de(&var, crate::minimap::RECT_FIJO);
        assert!(!cfg.use_minimap);
        let mut sec = paneo(0.0, 5, (0, 0), (5, 5));
        // Sin minimapa basta con que se rompa la vista.
        sec.extend(paneo(0.5, 2, (3000, 2000), (5, 5)));
        let (snaps, rechazados) = detectar(&cfg, &sec);
        assert_eq!(snaps.len(), 1);
        assert_eq!((snaps[0].t, snaps[0].jump, rechazados), (0.5, None, 0));
    }

    #[test]
    fn el_viewport_pide_pixeles_suficientes() {
        let m = |px: &[usize]| Mascara { w: 10, h: 10, px: (0..100).map(|i| px.contains(&i)).collect() };
        let (a, b) = (m(&[0, 1, 10, 11]), m(&[88, 89, 98, 99]));
        // Se van (0..1, 0..1) y llegan (8..9, 8..9): 8 en cada eje, de 10.
        assert_eq!(salto_viewport(Some(&a), Some(&b), 4), Some(8.0f64.hypot(8.0) / 10.0));
        assert_eq!(salto_viewport(Some(&a), Some(&b), 5), None);
        assert_eq!(salto_viewport(None, Some(&b), 1), None);
        let otra = Mascara { w: 5, h: 20, px: b.px.clone() };
        assert_eq!(salto_viewport(Some(&a), Some(&otra), 1), None);
    }

    #[test]
    fn entorno_como_el_script() {
        let cfg = Config::de(&sin_entorno, (0.0, 2.0, 0.0, 1.0));
        // Un recorte que no vale es el fijo.
        assert_eq!(cfg.mm, crate::minimap::RECT_FIJO);
        assert_eq!((cfg.sample_fps, cfg.work_w, cfg.work_h, cfg.max_stills), (10.0, 192, 108, 150));
        let var = |k: &str| {
            Some(match k {
                "VOD_SNAP_FPS" => " 5.5 ",
                "VOD_SNAP_W" => "1.5", // `int("1.5")` falla: el de siempre
                "VOD_SNAP_MM_X0" => "0.5",
                "VOD_SNAP_STILLS" => " No ",
                "VOD_SNAP_USE_MINIMAP" => "si",
                "VOD_SNAP_MAD" => "x",
                _ => return None,
            }
            .to_string())
        };
        let cfg = Config::de(&var, (0.1, 0.2, 0.3, 0.4));
        assert_eq!((cfg.sample_fps, cfg.work_w, cfg.mad_thresh), (5.5, 192, 0.085));
        assert_eq!(cfg.mm, (0.5, 0.2, 0.3, 0.4));
        assert!(!cfg.stills && cfg.use_minimap);
    }

    #[test]
    fn redondeo_de_negativos_como_python() {
        // round(-0.03561, 4) == -0.0356 ; round(-0.00004, 4) == -0.0
        assert_eq!(redondear(-0.03561, 4), -0.0356);
        assert_eq!(redondear(-0.00004, 4), 0.0);
        assert_eq!(redondear(27.9, 3), 27.9);
    }

    #[test]
    fn redondeo_como_python() {
        assert_eq!(redondear(1.0 / 3.0, 3), 0.333);
        assert_eq!(redondear(2.675, 2), 2.67); // 2.675 es 2.67499999...
        assert_eq!(redondear(0.12345, 4), 0.1235); // 0.12345000000000000417
        assert_eq!(redondear(0.5, 0), 0.0);
        assert_eq!(redondear(60.0 / 6.0, 2), 10.0);
    }

    #[test]
    fn solo_salen_las_muestras() {
        // 60 fps: paso 6.
        assert_eq!(filtro_muestras(6).unwrap(), r"select='not(mod(n\,6))'");
        // Paso 1: pasan todos y no hace falta filtro.
        assert_eq!(filtro_muestras(1), None);
    }

    #[test]
    fn el_still_salta_a_su_fotograma() {
        let a = |tam| {
            args_foto("v.mp4", 75, 60.0, tam, 82, Path::new("d/snap_0003.jpg"))
                .iter()
                .map(|s| s.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        };
        // Medio fotograma antes del 75 a 60 fps: el primero que sale es el 75.
        assert_eq!(
            a(Some((960, 540))),
            "-hide_banner -loglevel error -ss 1.241667 -i v.mp4 -map 0:v:0 -frames:v 1 -an -sn -dn \
             -vf scale=960:540:flags=area -c:v mjpeg -q:v 4 -pix_fmt yuvj420p -update 1 -y d/snap_0003.jpg"
        );
        // Sin reducir (vídeo de 960 o menos), sin filtro.
        assert!(!a(None).contains("-vf"));
    }

    #[test]
    fn fps_y_fotogramas_de_ffmpeg() {
        let cab = "  Stream #0:0[0x1](und): Video: h264 (High), yuv420p(progressive), 2560x1440 [SAR 1:1 DAR 16:9], 8073 kb/s, 60 fps, 60 tbr, 15360 tbn (default)\n\
                   [graph -1 input from stream 0:0 @ 0000] w:2560 h:1440 pixfmt:yuv420p tb:1/15360 fr:60/1 sar:1/1";
        assert_eq!(fps_de_cabecera(cab), Some(60.0));
        let ntsc = "  Stream #0:0: Video: h264, yuv420p, 1920x1080, 59.94 fps, 59.94 tbr, 60k tbn\n fr:60000/1001 sar:1/1";
        assert_eq!(fps_de_cabecera(ntsc), Some(60000.0 / 1001.0));
        // Sin fracción, el de la cabecera; sin `fps` en la cabecera, el grafo.
        assert_eq!(fps_de_cabecera("  Stream #0:0: Video: h264, 1920x1080, 29.97 fps, 29.97 tbr"), Some(29.97));
        assert_eq!(fps_de_cabecera("  Stream #0:0: Video: h264, 1920x1080, 30 tbr\n fr:30/1 sar"), Some(30.0));
        assert_eq!(fps_de_cabecera("nada"), None);

        let fin = "[in#0/mov,mp4 @ 0000]   Input stream #0:0 (video): 120 packets read (81985 bytes); 120 frames decoded; 0 decode errors; ";
        assert_eq!(descodificados(fin), Some(120));
        assert_eq!(descodificados("Input stream #0:1 (audio): 9 packets read; 9 frames decoded;"), None);
        assert_eq!(descodificados("frame=   40 fps=0.0"), None);
    }

    #[test]
    fn calidad_jpeg_en_la_escala_de_ffmpeg() {
        assert_eq!(q_ffmpeg(82), 4);
        assert_eq!(q_ffmpeg(100), 2);
        assert_eq!(q_ffmpeg(0), 14);
        assert_eq!(q_ffmpeg(500), 2);
    }

    /// El detector sobre un vídeo de verdad, para compararlo con el script.
    /// Pide `LR_SNAP_VIDEO`, `LR_SNAP_SALIDA` (el JSON) y `LR_FFMPEG`; con
    /// `LR_SNAP_STILLS`, guarda ahí los stills. Luego comprueba que parar
    /// corta la lectura.
    #[test]
    fn saltos_de_un_video() {
        let var = |k: &str| std::env::var(k).ok();
        let (Some(video), Some(salida), Some(ffmpeg)) = (var("LR_SNAP_VIDEO"), var("LR_SNAP_SALIDA"), var("LR_FFMPEG"))
        else {
            return;
        };
        let stills = var("LR_SNAP_STILLS").map(PathBuf::from);
        let e = Entrada {
            ffmpeg: &ffmpeg,
            video: &video,
            stills: stills.as_deref(),
            rect: crate::minimap::RECT_FIJO,
            var: &|k| std::env::var(k).ok(),
        };
        let inicio = std::time::Instant::now();
        let (mut avances, mut avisos, mut pids) = (Vec::new(), Vec::new(), Vec::new());
        let r = analizar(&e, &|| false, &mut |p| pids.push(p), &mut |p| avances.push(p), &mut |l| avisos.push(l));
        println!("en {:.2} s; avisos {avisos:?}; avance {} pasos", inicio.elapsed().as_secs_f64(), avances.len());
        let d = r.unwrap();
        std::fs::write(&salida, serde_json::to_string(&d).unwrap()).unwrap();
        // El PID se olvida antes de esperar a ffmpeg.
        assert!(pids.len() == 2 && pids[0] != 0 && pids[1] == 0, "{pids:?}");

        let leidos = std::cell::Cell::new(0);
        let parar = || {
            leidos.set(leidos.get() + 1);
            leidos.get() > 3
        };
        let e = Entrada { stills: None, ..e };
        let r = analizar(&e, &parar, &mut |_| {}, &mut |_| {}, &mut |_| {});
        assert!(matches!(r, Err(FalloSnaps::Parada)), "{r:?}");
    }
}
