use crate::storage::{MatchEvent, MatchMetadata, MouseEventData};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use uuid::Uuid;
use chrono::Local;
use tauri::{Emitter, Manager};

/// Localiza un recurso empaquetado (`rel`, p.ej. "python_scripts/analyzer.py")
/// probando, en orden: el directorio de recursos de Tauri (instalación real),
/// el directorio del ejecutable, y varias rutas de desarrollo. Devuelve la
/// primera que exista. Misma filosofía que `recorder::ffmpeg_path`.
pub(crate) fn resolve_resource(app: &tauri::AppHandle, rel: &str) -> Option<PathBuf> {
    // 1) Directorio oficial de recursos de Tauri (junto al .exe en producción)
    if let Ok(res_dir) = app.path().resource_dir() {
        let p = res_dir.join(rel);
        if p.exists() {
            return Some(p);
        }
    }
    // 2) Junto al ejecutable, con saltos hacia arriba para `tauri dev`
    //    (el exe vive en src-tauri/target/debug/ → la raíz del repo está a ../../../)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            for up in ["", "../../..", "../.."] {
                let p = if up.is_empty() {
                    parent.join(rel)
                } else {
                    parent.join(up).join(rel)
                };
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    // 3) Directorio de trabajo (en `tauri dev` suele ser src-tauri/)
    if let Ok(cwd) = std::env::current_dir() {
        let p = cwd.join(rel);
        if p.exists() {
            return Some(p);
        }
        if let Some(parent) = cwd.parent() {
            let p2 = parent.join(rel);
            if p2.exists() {
                return Some(p2);
            }
        }
    }
    None
}

/// Devuelve la ruta al intérprete de Python embebido si está empaquetado,
/// o cae al `python` del PATH del sistema (modo desarrollo).
pub(crate) fn python_command(app: &tauri::AppHandle) -> String {
    if let Some(p) = resolve_resource(app, "python-runtime/python.exe") {
        return p.to_string_lossy().to_string();
    }
    "python".to_string()
}

pub struct AnalyzerState {
    pub is_running: AtomicBool,
    /// PID del proceso en curso (0 = ninguno), para poder cancelarlo: el
    /// Python del analizador clásico o el ffmpeg que lee el vídeo.
    pub child_pid: AtomicU32,
    /// Marca que el usuario pidió cancelar (para distinguir fallo real de cancelación).
    pub cancel_requested: AtomicBool,
}

impl Default for AnalyzerState {
    fn default() -> Self {
        Self {
            is_running: AtomicBool::new(false),
            child_pid: AtomicU32::new(0),
            cancel_requested: AtomicBool::new(false),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct ProcessVodResponse {
    pub success: bool,
    pub message: String,
    pub metadata: Option<MatchMetadata>,
}

/// Salida estructurada del analizador de Python: eventos de ratón + metadatos
/// reales del vídeo (duración/dimensiones), para no hardcodear la duración.
#[derive(Deserialize)]
struct AnalyzerOutput {
    #[serde(default)]
    events: Vec<MouseEventData>,
    #[serde(default)]
    duration: f64,
}

/// Una línea de log del analizador hacia el frontend: `[HARDWARE] ...` va a
/// `hardware_info`, `PROGRESS:<pct>` a `vod_progress_pct` y el resto a
/// `vod_progress` como `AI Log: ...`.
fn emitir_log(app: &tauri::AppHandle, l: &str) {
    if l.starts_with("[HARDWARE]") {
        let msg = l.replace("[HARDWARE]", "");
        let _ = app.emit("hardware_info", msg.trim().to_string());
    } else if let Some(pct) = l.strip_prefix("PROGRESS:") {
        // Línea estructurada de progreso → evento numérico para una barra real
        if let Ok(v) = pct.trim().parse::<f64>() {
            let _ = app.emit("vod_progress_pct", v);
        }
    } else {
        let _ = app.emit("vod_progress", format!("AI Log: {}", l));
    }
}

/// El detector YOLO del cursor en Rust ([`crate::yolo::analizar`]): lo que
/// antes hacía `yolo_backend.py` con el runtime de Python empaquetado.
/// Devuelve los eventos y la duración, o el mensaje de fallo.
async fn analizar_yolo(
    app: &tauri::AppHandle,
    state: &tauri::State<'_, AnalyzerState>,
    video_path: String,
    modelo: PathBuf,
) -> Result<(Vec<MouseEventData>, f64, String), String> {
    let _ = app.emit("vod_progress", "Iniciando análisis YOLO (CPU)...");
    state.cancel_requested.store(false, Ordering::SeqCst);
    let ffmpeg = crate::proc::ffmpeg(app);
    let app_hilo = app.clone();
    // El PID que se guarda es el del ffmpeg que lee el vídeo: `cancel_vod` lo
    // mata y marca la cancelación, que también se mira en cada fotograma.
    let r = tokio::task::spawn_blocking(move || {
        let st = app_hilo.state::<AnalyzerState>();
        crate::onnx::iniciar_app(&app_hilo).map_err(crate::yolo::Fallo::Error)?;
        let parar = || st.cancel_requested.load(Ordering::SeqCst);
        let mut lanzado = |pid: u32| st.child_pid.store(pid, Ordering::SeqCst);
        let mut progreso = |pct: f64| {
            let _ = app_hilo.emit("vod_progress_pct", pct);
        };
        let mut aviso = |l: String| emitir_log(&app_hilo, &l);
        let var = |k: &str| std::env::var(k).ok();
        let e = crate::yolo::Entrada { ffmpeg: &ffmpeg, video: &video_path, modelo: &modelo, var: &var };
        crate::yolo::analizar(&e, &parar, &mut lanzado, &mut progreso, &mut aviso).map(|a| (a, video_path))
    })
    .await;
    state.child_pid.store(0, Ordering::SeqCst);
    match r {
        Ok(Ok((a, v))) => {
            let eventos = a
                .events
                .into_iter()
                .map(|e| MouseEventData { t: e.t, x: e.x as f64, y: e.y as f64, evt: e.evt.to_string() })
                .collect();
            Ok((eventos, a.duration, v))
        }
        Ok(Err(crate::yolo::Fallo::Parada)) => Err("Análisis cancelado.".to_string()),
        Ok(Err(crate::yolo::Fallo::Error(e))) => {
            log::warn!("process_vod: {e}");
            Err(e)
        }
        // Un pánico dentro llega como `Err` del `spawn_blocking`: se informa
        // como fallo y quien llama suelta el cerrojo igual.
        Err(e) => {
            log::error!("process_vod: pánico analizando el VOD: {e}");
            Err("El análisis falló. Revisa la consola para más detalles.".to_string())
        }
    }
}

#[tauri::command]
pub async fn process_vod(
    app: tauri::AppHandle,
    state: tauri::State<'_, AnalyzerState>,
    video_path: String,
) -> Result<ProcessVodResponse, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/process_vod");
    if state.is_running.swap(true, Ordering::SeqCst) {
        return Ok(ProcessVodResponse {
            success: false,
            message: "Ya hay un análisis de IA en curso. Por favor espera a que termine para evitar problemas de rendimiento.".to_string(),
            metadata: None,
        });
    }

    let video_p = Path::new(&video_path);
    if !video_p.exists() {
        state.is_running.store(false, Ordering::SeqCst);
        return Ok(ProcessVodResponse {
            success: false,
            message: "Video file not found".to_string(),
            metadata: None,
        });
    }

    println!("Iniciando procesamiento del VOD: {}", video_path);
    
    let _ = app.emit("vod_progress", "Iniciando análisis del cursor con OpenCV...");

    // --- Selección de backend ---
    //  1) YOLO en Rust (`crate::yolo`): modelo y onnxruntime.dll van
    //     EMPAQUETADOS como recursos. Es lo que reciben los usuarios.
    //  2) Clásico (template matching en Python): último recurso si faltan.
    if let (Some(modelo), Some(_)) =
        (resolve_resource(&app, crate::yolo::MODELO_REL), crate::onnx::dll(&app))
    {
        let result = analizar_yolo(&app, &state, video_path, modelo).await;
        return Ok(terminar_vod(&app, &state, result));
    }

    // Resolver rutas de recursos ANTES de entrar al hilo bloqueante. Así funciona
    // tanto en `tauri dev` como en la instalación empaquetada.
    let script_to_run = match resolve_resource(&app, "python_scripts/analyzer.py") {
        Some(p) => p,
        None => {
            state.is_running.store(false, Ordering::SeqCst);
            return Ok(ProcessVodResponse {
                success: false,
                message: "No se encontró analyzer.py. ¿Falta empaquetar python_scripts/?".to_string(),
                metadata: None,
            });
        }
    };
    let cursors_dir = resolve_resource(&app, "assets/cursors")
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let python_exe = python_command(&app);

    // Lanzamos el proceso de Python AQUÍ (cuerpo async) en vez de dentro del hilo
    // bloqueante, para poder guardar su PID y permitir la cancelación.
    let mut cmd = Command::new(&python_exe);
    cmd.env("PYTHONUNBUFFERED", "1")
        // Aceleradores medidos en HW real para el path clásico: OpenCL penaliza
        // y el ROI adaptativo casi duplica la velocidad (~1.85x).
        .env("VOD_USE_OPENCL", "0")
        .env("VOD_ADAPTIVE_ROI", "1")
        .arg(&script_to_run)
        .arg(&video_path)
        .arg(&cursors_dir); // argv[2]: carpeta de cursores (robusta al empaquetado)

    crate::proc::hide_console(&mut cmd);

    let mut child = match cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => {
            state.is_running.store(false, Ordering::SeqCst);
            let prog = python_exe.clone();
            return Ok(ProcessVodResponse {
                success: false,
                message: format!("Fallo al ejecutar Python ({}): {}", prog, e),
                metadata: None,
            });
        }
    };

    // Registrar el PID para que `cancel_vod` pueda matarlo.
    state.child_pid.store(child.id(), Ordering::SeqCst);
    state.cancel_requested.store(false, Ordering::SeqCst);

    // Hilo lector de stderr → eventos de progreso para el frontend.
    let stderr = child.stderr.take().unwrap();
    let app_clone = app.clone();
    std::thread::spawn(move || {
        let reader = BufReader::new(stderr);
        for l in reader.lines().map_while(Result::ok) {
            emitir_log(&app_clone, &l);
        }
    });

    // La espera (bloqueante) y el parseo van en spawn_blocking.
    let result = tokio::task::spawn_blocking(move || {
        let output = child
            .wait_with_output()
            .map_err(|e| format!("Error esperando a python: {}", e))?;

        if !output.status.success() {
            return Err("El análisis falló. Revisa la consola para más detalles.".to_string());
        }

        let stdout = String::from_utf8_lossy(&output.stdout);

        // Parseo del formato estructurado. Si falla, lo reportamos como error real
        // en vez de fingir un análisis vacío exitoso.
        let parsed: AnalyzerOutput = serde_json::from_str(&stdout).map_err(|e| {
            let preview: String = stdout.chars().take(200).collect();
            format!("No se pudo interpretar la salida del analizador: {}. Salida: {}", e, preview)
        })?;

        Ok((parsed.events, parsed.duration, video_path))
    })
    .await
    .unwrap();

    // El proceso terminó: ya no hay PID que cancelar.
    state.child_pid.store(0, Ordering::SeqCst);

    Ok(terminar_vod(&app, &state, result))
}

/// El final común de los dos analizadores: guarda la partida del VOD con sus
/// eventos, o informa del fallo; en los dos casos suelta el cerrojo.
fn terminar_vod(
    app: &tauri::AppHandle,
    state: &tauri::State<'_, AnalyzerState>,
    result: Result<(Vec<MouseEventData>, f64, String), String>,
) -> ProcessVodResponse {
    let (detected_clicks, video_duration, v_path) = match result {
        Ok(res) => res,
        Err(e) => {
            state.is_running.store(false, Ordering::SeqCst);
            // Si el usuario pidió cancelar, el "fallo" es esperado: mensaje claro.
            let cancelled = state.cancel_requested.swap(false, Ordering::SeqCst);
            let message = if cancelled {
                "Análisis cancelado.".to_string()
            } else {
                e
            };
            return ProcessVodResponse { success: false, message, metadata: None };
        }
    };

    let match_id = format!("vod_{}", Uuid::new_v4().to_string());
    
    let new_metadata = MatchMetadata {
        id: match_id.clone(),
        // Duración real reportada por el analizador (fallback defensivo si viene 0).
        game_duration: if video_duration > 0.0 { video_duration } else { 1800.0 },
        video_path: v_path,
        video_deleted: false,
        result: "Unknown".to_string(),
        champion: "VOD Analysis".to_string(),
        date: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        events: vec![MatchEvent::plain(
            "GameStart",
            None,
            0.0,
            "VOD processed with OpenCV".to_string(),
        )],
        apm: 0.0,
        apm_series: vec![],
        mouse_events: detected_clicks,
        // El analizador de VOD detecta el cursor SOBRE el vídeo: sus coordenadas ya
        // están en el espacio del vídeo, así que no hay reescalado que aplicar.
        mouse_space_w: 0,
        mouse_space_h: 0,
        // Un VOD es de otro jugador: los ajustes de ESTA máquina no dicen nada.
        hud_settings: None,
        riot_match_id: None,
        kda: None,
        gold_earned: None,
        damage_dealt: None,
        participants: Vec::new(),
        queue: None,
        objectives: Vec::new(),
        item_purchases: Vec::new(),
        gold_diff_15: None,
        xp_diff_15: None,
        jungle_cs_diff_15: None,
        cs_diff_15: None,
        gank_impact_15: None,
        lane_result: None,
        impact_rank: None,
        impact_percentile: None,
        impact_backfill_v: 0,
        patch: None,
        tier_bucket: None,
        rank_tier: None,
        rank_division: None,
        rank_lp: None,
        timeline_markers: Vec::new(),
        minute_frames: Vec::new(),
        comments: Vec::new(),
        reviewed_moments: Vec::new(),
        is_vod: true,
        camera_snaps: Vec::new(),
        // Todo lo que detecta el analizador ya está en tiempo de vídeo.
        video_offset: Some(0.0),
        game_id: None,
        platform_id: None,
    };

    let _ = app.emit("vod_progress", "Análisis finalizado.");

    // Guardar en el disco (en la carpeta VODsReviews)
    let _ = crate::storage::save_match_metadata(&new_metadata);

    state.is_running.store(false, Ordering::SeqCst);

    ProcessVodResponse {
        success: true,
        message: format!("VOD analizado. Clics y tracking detectados: {}", new_metadata.mouse_events.len()),
        metadata: Some(new_metadata),
    }
}

/// Cancela el análisis de VOD en curso matando el proceso que lee el vídeo
/// (el ffmpeg del detector YOLO, o el Python del clásico, con su árbol).
/// No-op si no hay ninguno corriendo.
#[tauri::command]
pub fn cancel_vod(state: tauri::State<'_, AnalyzerState>) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/cancel_vod");
    if !state.is_running.load(Ordering::SeqCst) {
        return Ok(());
    }
    // Marcamos la cancelación para que process_vod no la reporte como error real.
    // Va antes de mirar el PID: los analizadores en Rust la miran en cada
    // fotograma, también mientras no hay ffmpeg (cargando el modelo).
    state.cancel_requested.store(true, Ordering::SeqCst);
    let pid = state.child_pid.load(Ordering::SeqCst);
    if pid == 0 {
        return Ok(());
    }

    // En Windows matamos el árbol completo (taskkill /T) para que no quede Python huérfano.
    let _ = crate::proc::hide_console(
        Command::new("taskkill").args(["/F", "/T", "/PID", &pid.to_string()]),
    )
    .output();

    Ok(())
}
