use super::*;

#[tauri::command]
pub fn get_recorder_status(state: State<'_, Arc<RecorderState>>) -> bool {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_recorder_status");
    is_recording(&state)
}

/// Guarda un clip con los últimos segundos de juego (replay buffer). Devuelve la ruta del clip.
///
/// Misma ruta que el atajo global de `ultimate.rs`: el clip acaba en la carpeta
/// de la partida con el nombre `<match_id>_clip_<mmss>.mp4`, que es el único que
/// `get_all_clips` sabe listar.
#[tauri::command]
// `async`: guardar espera al servidor de grabación, y un comando síncrono la
// haría en el hilo de la ventana.
pub async fn save_replay_clip(
    app: tauri::AppHandle,
    state: State<'_, Arc<RecorderState>>,
) -> Result<String, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/save_replay_clip");
    match crate::recorder::save_replay(&state) {
        Ok(path) => {
            emit_recorder_alert(&app, "replay_saved", "Replay clip saved", Some(path.clone()));
            Ok(path)
        }
        Err(e) => {
            emit_recorder_alert(
                &app,
                "replay_failed",
                "Could not save the replay clip",
                Some(e.clone()),
            );
            Err(e)
        }
    }
}

#[derive(serde::Serialize)]
pub struct AudioStatus {
    /// Dispositivo de captura de audio del sistema detectado (sonido del juego), si existe.
    pub system_audio_device: Option<String>,
    /// Todos los dispositivos de audio DirectShow disponibles.
    pub all_devices: Vec<String>,
    /// true si hay una fuente válida para capturar el sonido del juego.
    pub ready_for_game_audio: bool,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct VideoSettings {
    pub fps: i32,
    pub quality: String, // "High", "Medium", "Low"
    /// Lienzo de grabación: "native" (lo que mida el cliente de League, acotado
    /// a 1440p), "1080p" o "1440p". Ver `recorder::canvas_size`.
    #[serde(default = "default_resolution")]
    pub resolution: String,
}

fn default_resolution() -> String {
    "native".to_string()
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            fps: 60,
            quality: "High".to_string(),
            resolution: default_resolution(),
        }
    }
}

#[tauri::command]
pub fn get_video_settings(state: State<'_, Arc<std::sync::Mutex<VideoSettings>>>) -> VideoSettings {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_video_settings");
    state.lock().unwrap().clone()
}

#[tauri::command]
pub fn set_video_settings(
    fps: i32,
    quality: String,
    // Opcional a propósito: la pantalla de ajustes todavía no lo manda y no debe
    // resetear la resolución a "native" cada vez que se toca la calidad.
    resolution: Option<String>,
    state: State<'_, Arc<std::sync::Mutex<VideoSettings>>>,
) -> VideoSettings {
    let _medida = crate::medida::Tramo::nuevo("cmd/set_video_settings");
    let mut s = state.lock().unwrap();
    s.fps = fps;
    s.quality = quality;
    if let Some(r) = resolution {
        // Un valor desconocido se trata como "native" en vez de guardarse tal
        // cual: así nunca queda una config que la grabadora no sepa interpretar.
        s.resolution = match r.as_str() {
            "1080p" => "1080p".to_string(),
            "1440p" => "1440p".to_string(),
            _ => default_resolution(),
        };
    }
    s.clone()
}

/// Estado real de la captura de sonido del juego.
///
/// Era un stub que devolvía `ready_for_game_audio: true` pasara lo que pasase.
/// Ahora hay dos fuentes de verdad, de la más fuerte a la más débil:
///   1. si hay (o hubo) un servidor de grabación, lo que él contestó sobre si la
///      fuente `wasapi_output_capture` llegó a crearse;
///   2. si aún no se ha grabado nada, si el sistema tiene siquiera un dispositivo
///      de reproducción — sin salida de audio no hay loopback posible.
#[tauri::command]
pub async fn get_audio_status(state: State<'_, Arc<RecorderState>>) -> Result<AudioStatus, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_audio_status");
    // Fuera del hilo principal: preguntar al servidor y buscar el dispositivo
    // de audio tarda 50-80 ms (medido al arrancar), y como comando síncrono
    // retenía detrás las demás peticiones del arranque, la lista incluida.
    let estado = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || estado_del_audio(&estado))
        .await
        .map_err(|e| e.to_string())
}

fn estado_del_audio(state: &Arc<RecorderState>) -> AudioStatus {
    // Mientras hay algo grabando se le pregunta al servidor; si no, vale la
    // última respuesta que dio (con la tubería parada la fuente de audio no
    // existe, así que preguntar entonces siempre diría "no" y sería mentira).
    let del_servidor = crate::recorder::probe_status(&state)
        .filter(|s| s.active)
        .map(|s| s.audio)
        .or_else(|| crate::recorder::last_audio_ok(&state));
    let system_audio_device = detect_system_audio_device();
    let ready_for_game_audio = del_servidor.unwrap_or_else(|| system_audio_device.is_some());
    AudioStatus {
        ready_for_game_audio,
        system_audio_device: if ready_for_game_audio {
            system_audio_device
        } else {
            None
        },
        // La lista de dispositivos DirectShow murió con el motor de ffmpeg: OBS
        // captura el loopback del dispositivo por defecto y no hay nada que
        // elegir. Se deja vacía en vez de inventar entradas.
        all_devices: vec![],
    }
}

#[tauri::command]
pub async fn start_manual_recording(
    id: String,
    state: State<'_, Arc<RecorderState>>,
    active_match: State<'_, Arc<ActiveMatchState>>,
    video_settings: State<'_, Arc<std::sync::Mutex<VideoSettings>>>,
) -> Result<String, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/start_manual_recording");
    let settings = video_settings.lock().unwrap().clone();
    let path = start_recording(&id, &state, &settings)?;

    // Configurar estado manual
    *active_match.id.lock().await = id;
    *active_match.champion.lock().await = "Manual Test".to_string();
    *active_match.active_player.lock().await = "Player".to_string();
    active_match.events.lock().await.clear();
    active_match.mouse_events.lock().await.clear();
    *active_match.is_auto_recording.lock().await = false;
    *active_match.recording_start.lock().await = Some(std::time::Instant::now());
    *active_match.has_video.lock().await = true;
    active_match.en_curso.store(true, Ordering::SeqCst);
    // Una vez basta: de una grabación de prueba solo importa el vídeo.
    crate::recuperacion::guardar(&estado_manual(&active_match).await, &[], None);

    Ok(path)
}

#[tauri::command]
pub async fn stop_manual_recording(
    state: State<'_, Arc<RecorderState>>,
    active_match: State<'_, Arc<ActiveMatchState>>,
) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/stop_manual_recording");
    parar_manual(&state, &active_match).await
}

/// Lo que se sabe de una grabación de prueba.
async fn estado_manual(active_match: &ActiveMatchState) -> Estado {
    Estado {
        id: active_match.id.lock().await.clone(),
        manual: true,
        champion: active_match.champion.lock().await.clone(),
        fecha: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        // Solo el principio y el final REALES. El "Test kill" del segundo 12,5 que
        // había aquí era un suceso inventado que la línea de tiempo pintaba como
        // si hubiera pasado.
        events: vec![MatchEvent::plain("GameStart", None, 0.0, "Manual recording started".to_string())],
        // La grabación manual empieza y acaba con el vídeo: no hay carga que descontar.
        game_time_offset: Some(0.0),
        mouse_space: crate::ultimate::mouse_coordinate_space(),
        // Una grabación manual no pasa por el arranque de partida: se leen aquí,
        // que es lo más cerca que hay del momento en que se jugó.
        hud_settings: crate::ajustes_juego::detectar(),
        ..Default::default()
    }
}

pub(super) async fn parar_manual(state: &RecorderState, active_match: &ActiveMatchState) -> Result<(), String> {
    // El error de `stop` no aborta el guardado: la grabación de prueba puede
    // haber quedado en disco igualmente y, si no, el metadata con `video_path`
    // vacío es justo lo que explica por qué no hay vídeo.
    let fallo_al_parar = stop_recording(state).err();
    crate::storage::check_storage_quota();

    // Guardar metadata de la prueba manual
    let mut estado = estado_manual(active_match).await;
    if !estado.id.is_empty() {
        // Duración REAL, no los 30 s inventados de antes: se medía desde que
        // empezó la grabación y nadie la miraba.
        let duracion = active_match
            .recording_start
            .lock()
            .await
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0);
        let mp4 = crate::storage::get_match_dir(&estado.id).join(format!("{}.mp4", estado.id));
        estado.events.push(MatchEvent::plain(
            "GameEnd",
            Some("recording"),
            duracion,
            "Manual recording finished".to_string(),
        ));
        // Sin partida que ganar ni perder el resultado queda en "Unknown": decir
        // "Victory" era una etiqueta falsa que la biblioteca contaba como tal.
        let estela = active_match.mouse_events.lock().await.clone();
        let mut metadata = estado.metadata(estela, duracion, duracion, video_path_si_sirve(&mp4));
        // Ya no se traga el error: si el metadata no se escribe, la grabación
        // existe en disco pero la biblioteca no la ve nunca. Eso hay que decirlo.
        crate::recuperacion::guardar_partida(&mut metadata, &estado)
            .map_err(|e| format!("No se pudieron guardar los metadatos: {e}"))?;
        crate::recuperacion::olvidar(&estado.id);
    }
    // El botón de parar también vale para una partida detectada, que sigue viva
    // (sin vídeo) hasta que acabe el juego.
    if !*active_match.is_auto_recording.lock().await {
        active_match.en_curso.store(false, Ordering::SeqCst);
    }

    match fallo_al_parar {
        Some(e) => Err(format!("The recording did not close cleanly: {e}")),
        None => Ok(()),
    }
}
