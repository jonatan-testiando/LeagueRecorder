use super::*;

/// A partir de cuántos segundos de reloj damos la partida por empezada de verdad.
/// Sirve para no fijar el desfase vídeo↔partida durante la pantalla de carga.
const GAME_CLOCK_RUNNING_SECS: f64 = 3.0;

/// En qué punto está la partida que acaba de terminar. Se emite como `post_game`.
///
/// `analyzing` al guardarla y `ready` cuando acaba la sincronización con Riot,
/// que es también su análisis (marcador, línea de tiempo, impacto). Con esto la
/// interfaz avisa, pide atención en la barra de tareas y abre la partida sin
/// esperar a que el usuario entre a buscarla.
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct PostGame {
    pub match_id: String,
    /// "analyzing" | "ready"
    pub stage: &'static str,
    /// Solo en `ready`: "ok" | "error".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<&'static str>,
    /// Clave estable del fallo, que traduce el frontend: "no_key" | "no_tag"
    /// | "not_published" | "not_found" | "failed".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    /// El motivo técnico, de respaldo para `failed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl PostGame {
    fn analizando(match_id: &str) -> Self {
        Self {
            match_id: match_id.to_string(),
            stage: "analyzing",
            status: None,
            reason: None,
            detail: None,
        }
    }

    /// Lo que se cuenta según cómo acabó la sincronización.
    fn listo(match_id: &str, r: &Result<MatchMetadata, String>) -> Self {
        let (status, reason, detail) = match r {
            Ok(m) if m.riot_match_id.is_some() => ("ok", None, None),
            // Sin error pero sin partida: el Riot ID no está entre los diez, o
            // ninguna de las últimas cuadra en duración.
            Ok(_) => ("error", Some("not_found"), None),
            Err(e) if e == crate::riot_api::SYNC_SIN_CLAVE => ("error", Some("no_key"), None),
            Err(e) if e.starts_with(crate::riot_api::SYNC_SIN_ETIQUETA) => {
                ("error", Some("no_tag"), None)
            }
            Err(e) if e.starts_with(crate::riot_api::SYNC_PENDIENTE) => {
                ("error", Some("not_published"), None)
            }
            Err(e) => ("error", Some("failed"), Some(e.clone())),
        };
        Self {
            match_id: match_id.to_string(),
            stage: "ready",
            status: Some(status),
            reason,
            detail,
        }
    }
}

fn emit_post_game(app: &tauri::AppHandle, ev: PostGame) {
    let _ = app.emit("post_game", ev);
}

// Estructura para almacenar el estado de la partida actual en el worker de background
pub struct ActiveMatchState {
    pub id: Mutex<String>,
    pub champion: Mutex<String>,
    pub active_player: Mutex<String>,
    pub player_team: Mutex<String>,               // "ORDER"/"CHAOS"
    pub team_map: Mutex<HashMap<String, String>>, // summonerName(lower) -> team
    pub events: Mutex<Vec<MatchEvent>>,
    pub is_auto_recording: Mutex<bool>,
    pub apm_samples: Mutex<Vec<(f64, u64)>>, // (tiempo de juego, acciones acumuladas)
    /// (tiempo de juego, oro actual), una por vuelta del bucle (~1 s). Ver `gold.rs`.
    pub gold_samples: Mutex<Vec<(f64, f64)>>,
    pub mouse_events: Mutex<Vec<MouseEventData>>,
    pub recording_start: Mutex<Option<std::time::Instant>>,
    pub game_time_offset: Mutex<Option<f64>>,
    /// ¿Esta sesión tiene vídeo? Se pone a false si la grabación no arrancó, si
    /// el disco no daba para empezarla o si el output se murió a media partida.
    /// La partida se sigue registrando entera (eventos, APM, entrenamiento): lo
    /// único que cambia es que su `video_path` acabará vacío.
    pub has_video: Mutex<bool>,
    /// Los ajustes del HUD de League leídos al empezar la partida. De ellos
    /// sale el rectángulo del minimapa (ver `camera_input::Calibracion`) y van
    /// a la metadata al guardar.
    pub hud_settings: Mutex<Option<crate::ajustes_juego::HudSettings>>,
    /// La partida según el cliente de League (`gameId`, cola, plataforma). Se
    /// toma durante la sesión, en cuanto el LCU la da por empezada, y acaba en
    /// los metadatos: es lo que deja sincronizar con Riot por id exacto en vez
    /// de por duración. `None` si el cliente no contestó (o no estaba).
    pub lcu_game: Mutex<Option<crate::lcu::PartidaLcu>>,
    /// Segundos que la sesión pasó esperando a un juego que se cayó con la
    /// partida viva y volvió. Están en el vídeo, pero no son partida: el APM
    /// medio no los cuenta.
    pub sin_juego: Mutex<f64>,
    /// Hay una partida (o una grabación de prueba) sin guardar. Lo que no puede
    /// pasar mientras valga `true`: instalar una actualización.
    pub en_curso: AtomicBool,
    /// La app se cierra: el monitor guarda lo que haya y contesta en `cerrada`.
    saliendo: AtomicBool,
    cerrada: AtomicBool,
    despertar: tokio::sync::Notify,
}

impl ActiveMatchState {
    /// Guarda la partida en curso antes de cerrar la app y espera a que esté en
    /// disco, `max` como mucho. Si no da tiempo no se pierde: queda la copia de
    /// `recuperacion` y se monta al volver a abrir.
    ///
    /// Bloquea: nunca desde el hilo de la ventana, que el guardado usa.
    pub fn cerrar_partida(&self, max: Duration) {
        if !self.en_curso.load(Ordering::SeqCst) {
            return;
        }
        self.saliendo.store(true, Ordering::SeqCst);
        self.despertar.notify_one();
        let desde = std::time::Instant::now();
        while !self.cerrada.load(Ordering::SeqCst) && desde.elapsed() < max {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Default for ActiveMatchState {
    fn default() -> Self {
        Self {
            id: Mutex::new(String::new()),
            champion: Mutex::new("Unknown".to_string()),
            active_player: Mutex::new(String::new()),
            player_team: Mutex::new("ORDER".to_string()),
            team_map: Mutex::new(HashMap::new()),
            events: Mutex::new(Vec::new()),
            is_auto_recording: Mutex::new(false),
            apm_samples: Mutex::new(Vec::new()),
            gold_samples: Mutex::new(Vec::new()),
            mouse_events: Mutex::new(Vec::new()),
            recording_start: Mutex::new(None),
            game_time_offset: Mutex::new(None),
            has_video: Mutex::new(false),
            hud_settings: Mutex::new(None),
            lcu_game: Mutex::new(None),
            sin_juego: Mutex::new(0.0),
            en_curso: AtomicBool::new(false),
            saliendo: AtomicBool::new(false),
            cerrada: AtomicBool::new(false),
            despertar: tokio::sync::Notify::new(),
        }
    }
}

/// Ruta del mp4 si de verdad hay un vídeo utilizable ahí, y cadena vacía si no.
///
/// Un fichero que no existe o que pesa 0 bytes es lo que deja una grabación que
/// nunca arrancó o que murió antes de escribir nada. Guardar su ruta hacía que
/// el reproductor intentara abrirlo y fallara sin explicar por qué; con la ruta
/// vacía el frontend puede decir "esta partida no tiene vídeo".
pub(super) fn video_path_si_sirve(mp4: &std::path::Path) -> String {
    match std::fs::metadata(mp4) {
        Ok(m) if m.len() > 0 => mp4.to_string_lossy().to_string(),
        _ => String::new(),
    }
}

/// Bucle de segundo plano que corre indefinidamente detectando el juego y grabando de forma automatizada
pub fn spawn_background_monitor(
    recorder_state: Arc<RecorderState>,
    active_match: Arc<ActiveMatchState>,
    ult_state: Arc<UltState>,
    video_settings_state: Arc<std::sync::Mutex<VideoSettings>>,
    training_state: Arc<TrainingState>,
    app: tauri::AppHandle,
) {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            // La retención se pasaba SOLO al parar una grabación: quien deja la
            // app abierta sin jugar nunca la ejecutaba, y quien tiene el borrado
            // por edad activado no veía desaparecer nada hasta la siguiente
            // partida. Ahora al arrancar y cada hora.
            crate::storage::check_storage_quota();
            let mut last_quota_pass = std::time::Instant::now();

            let api_client = LolApiClient::new();
            let mut last_event_id = -1;
            let mut game_start_time = Local::now();
            let mut close_grace_ticks = 0;
            // Evita reiniciar la grabación durante la pantalla post-partida (la API sigue viva).
            let mut awaiting_new_game = false;
            // Seguimiento del tiempo de juego para alinear en el vídeo los eventos
            // que llegan por teclado/ratón (teclas de cámara, estela, muestras de APM).
            let mut last_game_time: f64 = 0.0;
            let mut last_game_time_at = std::time::Instant::now();
            let mut last_ult_time: f64 = -100.0;
            // Entrenamiento de cámara: fotos del estado de la partida (para el quiz) y
            // pulsaciones de las teclas de cámara aliada (para las métricas).
            let mut snapshots: Vec<GameSnapshot> = Vec::new();
            let mut cam_presses: Vec<CameraPress> = Vec::new();
            // Clics de minimapa con su carril, en tiempo de juego. El metrónomo
            // los acepta como respuesta igual que una tecla de cámara: es el
            // gesto con el que la mayoría mira el mapa.
            let mut cam_looks: Vec<(f64, &'static str)> = Vec::new();
            // Se vuelve a medir al empezar cada partida: aquí la ventana del juego
            // aún no suele existir y la medida cae al monitor principal.
            let mut espacio_raton = crate::ultimate::mouse_coordinate_space();
            let mut last_snapshot_time: f64 = -1e9;
            // Metrónomo: rotación de roles, aviso pendiente y resultados.
            let mut metro: MetronomeRunner = MetronomeRunner::default();
            // Config de entrenamiento: se relee al empezar cada partida, no en cada
            // tick (sería un acceso a disco por segundo durante toda la partida).
            let mut tcfg = crate::training::load_config();
            // Hay partida en curso. Se sigue APARTE de si la grabación arrancó: el
            // entrenamiento (eventos, teclas de cámara, quiz) solo necesita la API del
            // juego y el teclado, así que un fallo de la grabadora no debe cegarlo.
            let mut session_active = false;
            // Sondeo de vida del output de OBS: `is_recording` solo dice si
            // QUEREMOS grabar. Cada 5 ticks se le pregunta al servidor si sigue
            // emitiendo de verdad, y el aviso de muerte se da UNA vez por sesión.
            let mut liveness_ticks: u32 = 0;
            let mut death_reported = false;
            // Desde cuándo no contesta la API del juego con la sesión abierta, y
            // si la sesión está esperando a que vuelva un juego caído con la
            // partida viva (ver `lcu::seguir_esperando`).
            let mut caido_desde: Option<std::time::Instant> = None;
            let mut esperando_juego = false;
            // Hora de partida del último suceso visto y, tras la vuelta de un
            // juego caído, hasta dónde los sucesos que repita ya están guardados.
            let mut ultimo_t_suceso = f64::NEG_INFINITY;
            let mut sucesos_hasta = f64::NEG_INFINITY;

            let mut ultimo_guardado = std::time::Instant::now();

            loop {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                    _ = active_match.despertar.notified() => {}
                }

                // La app se cierra: se guarda lo que haya y el monitor acaba aquí.
                if active_match.saliendo.load(Ordering::SeqCst) {
                    if session_active {
                        println!("La app se cierra con la partida en curso: se guarda lo grabado hasta ahora.");
                        let snaps = cam_presses.iter().map(|c| c.t).collect::<Vec<_>>();
                        persist_awareness(&app, &active_match, &training_state, &mut snapshots, &mut cam_presses, &mut metro, last_game_time).await;
                        finalize_match(&app, &recorder_state, &active_match, &ult_state, game_start_time, snaps, Fin::AppCerrada).await;
                    } else if is_recording(&recorder_state) {
                        if let Err(e) = parar_manual(&recorder_state, &active_match).await {
                            eprintln!("La grabación de prueba no cerró bien: {e}");
                        }
                    }
                    active_match.cerrada.store(true, Ordering::SeqCst);
                    return;
                }

                // Pasada de retención cada hora, juegue o no.
                if last_quota_pass.elapsed() >= Duration::from_secs(3600) {
                    crate::storage::check_storage_quota();
                    last_quota_pass = std::time::Instant::now();
                }

                // Comprobar si el servidor local está vivo llamando a get_events().
                // Si responde Ok, significa que el juego está activo (independiente de si algún endpoint da 404 momentáneo).
                let events_result = api_client.get_events().await;
                let lol_running = events_result.is_ok();

                if lol_running && !session_active && !awaiting_new_game {
                    session_active = true;
                    active_match.en_curso.store(true, Ordering::SeqCst);
                    // La partida manda: el análisis que se lanzó solo se aparta.
                    crate::minimap::empieza_partida();
                    let match_id = format!("match_{}", Local::now().format("%Y%m%d_%H%M%S"));
                    println!("Detección automática: Servidor del juego detectado en el puerto 2999. Grabadora activa.");

                    // Inicializar metadatos de partida activa con valores por defecto
                    // y los iremos actualizando en diferido
                    *active_match.id.lock().await = match_id.clone();
                    *active_match.champion.lock().await = "Unknown".to_string();
                    *active_match.active_player.lock().await = "Player".to_string();
                    active_match.events.lock().await.clear();
                    *active_match.is_auto_recording.lock().await = true;
                    last_event_id = -1;
                    game_start_time = Local::now();
                    close_grace_ticks = 0;
                    caido_desde = None;
                    esperando_juego = false;
                    ultimo_t_suceso = f64::NEG_INFINITY;
                    sucesos_hasta = f64::NEG_INFINITY;
                    *active_match.sin_juego.lock().await = 0.0;
                    // Reiniciar el seguimiento de tiempo de juego para la nueva partida.
                    last_game_time = 0.0;
                    last_game_time_at = std::time::Instant::now();
                    *active_match.game_time_offset.lock().await = None;
                    // Reiniciar el conteo de acciones (APM) y empezar a contar.
                    ult_state.actions.store(0, Ordering::Relaxed);
                    ult_state.counting.store(true, Ordering::Relaxed);
                    ult_state.presses.lock().unwrap().clear();
                    last_ult_time = -100.0;
                    // Empezar a registrar las teclas de cámara aliada de esta partida.
                    training_state.reset();
                    training_state.active.store(true, Ordering::Relaxed);
                    // Recargamos la config por si cambió entre partidas.
                    tcfg = crate::training::load_config();
                    training_state.set_bindings(tcfg.bindings.clone());
                    snapshots.clear();
                    cam_presses.clear();
                    last_snapshot_time = -1e9;
                    // El primer aviso espera a que empiece la fase de líneas: pedir
                    // que mires al top mientras compras en la base no entrena nada.
                    metro.start(&tcfg, 90.0);
                    if metro.is_enabled() {
                        crate::overlay::show(&app);
                    }
                    active_match.apm_samples.lock().await.clear();
                    active_match.gold_samples.lock().await.clear();
                    active_match.mouse_events.lock().await.clear();
                    ult_state.mouse_events.lock().unwrap().clear();
                    // El cliente pasa a "InProgress" antes de que el juego abra el
                    // puerto 2999, así que normalmente el gameId ya está aquí. Si
                    // no, se reintenta en cada vuelta mientras dure la sesión.
                    *active_match.lcu_game.lock().await = crate::lcu::partida_en_curso();

                    // Dónde está el minimapa en ESTA partida: el tamaño y el lado
                    // que el jugador tenga puestos en League. Sin esto se usaba el
                    // rectángulo de la máquina de desarrollo para todo el mundo.
                    espacio_raton = crate::ultimate::mouse_coordinate_space();
                    let hud = crate::ajustes_juego::detectar();
                    match &hud {
                        Some(a) => log::info!(
                            "minimapa: escala {} {} ({:?}x{:?}, modo {:?}) de {}",
                            a.minimap_scale,
                            if a.flip_minimap { "a la izquierda" } else { "a la derecha" },
                            a.width,
                            a.height,
                            a.window_mode,
                            a.install_dir
                        ),
                        None => log::warn!("minimapa: no se encontraron los ajustes de League; se usa la escala forzada en Ajustes o, sin ella, el rectángulo de siempre"),
                    }
                    *active_match.hud_settings.lock().await = hud;

                    // Registrar evento inicial
                    active_match.events.lock().await.push(MatchEvent::plain(
                        "GameStart",
                        None,
                        0.0,
                        "Game start".to_string(),
                    ));

                    // Iniciar grabación. La partida sigue "activa" aunque no haya vídeo: el
                    // entrenamiento y los eventos se recogen igual (antes esto reintentaba en
                    // bucle cada segundo y dejaba todo lo demás sin ejecutarse nunca). Lo que
                    // cambia es que ahora se DICE, en vez de morir en un eprintln.
                    *active_match.has_video.lock().await = false;
                    liveness_ticks = 0;
                    death_reported = false;

                    // La primera copia va antes que el vídeo: así nunca hay un mp4 de
                    // partida del que no se sepa nada.
                    ultimo_guardado = std::time::Instant::now();
                    crate::recuperacion::guardar(
                        &estado_de(&active_match, game_start_time, 0.0, Vec::new()).await,
                        &[],
                        None,
                    );

                    // Espacio físico ANTES de empezar: una grabación que arranca en un
                    // disco a cero se corta a los pocos minutos y encima se lleva por
                    // delante el resto de la sesión.
                    let libres = crate::storage::free_disk_bytes(&crate::storage::get_videos_dir());
                    let sin_sitio = libres.map_or(false, |b| b < crate::storage::DISK_FULL_BYTES);
                    if sin_sitio {
                        let gb = libres.unwrap_or(0) as f64 / 1024f64.powi(3);
                        eprintln!("Disco lleno ({gb:.1} GB libres): no se graba esta partida.");
                        emit_recorder_alert(
                            &app,
                            "disk_full",
                            "Not enough free disk space to record this game",
                            Some(format!("{gb:.1} GB free")),
                        );
                        // Un intento de liberar sitio para la SIGUIENTE partida.
                        crate::storage::check_storage_quota();
                        last_quota_pass = std::time::Instant::now();
                    } else {
                        if let Some(b) = libres {
                            if b < crate::storage::DISK_LOW_BYTES {
                                let gb = b as f64 / 1024f64.powi(3);
                                emit_recorder_alert(
                                    &app,
                                    "disk_low",
                                    "Running low on disk space",
                                    Some(format!("{gb:.1} GB free")),
                                );
                            }
                        }
                        let settings = video_settings_state.lock().unwrap().clone();
                        if let Err(e) = start_recording(&match_id, &recorder_state, &settings) {
                            eprintln!("Fallo al iniciar grabación (se sigue registrando la partida sin vídeo): {}", e);
                            emit_recorder_alert(
                                &app,
                                "start_failed",
                                "Recording could not be started; the game is still being tracked",
                                Some(e),
                            );
                        } else {
                            *active_match.recording_start.lock().await =
                                Some(std::time::Instant::now());
                            *active_match.has_video.lock().await = true;
                        }
                    }
                } else if !lol_running && session_active {
                    // Salida brusca SIN evento GameEnd (cierre/crash). Usamos ticks de gracia
                    // por si es un fallo momentáneo de la API.
                    //
                    // Salvo que el cliente diga que la partida acabó: si el LCU vio esta
                    // partida en curso y ahora está en estadísticas, honor o sala, la API
                    // no se ha caído un momento, se ha cerrado el juego.
                    let fin_lcu = active_match.lcu_game.lock().await.is_some()
                        && crate::lcu::partida_terminada() == Some(true);
                    let caido = caido_desde.get_or_insert_with(std::time::Instant::now).elapsed();
                    close_grace_ticks += 1;
                    // Pasada la gracia, si el cliente dice que el juego de ESTA partida se
                    // cayó con la partida viva (`Reconnect`) o se está relanzando, se le
                    // espera: misma sesión, mismo match_id y la grabación en marcha. Antes
                    // se guardaba media partida y la vuelta empezaba otra grabación.
                    let partida = active_match.lcu_game.lock().await.as_ref().map(|p| p.game_id);
                    if !fin_lcu && close_grace_ticks >= 3 && crate::lcu::esperar_reconexion(partida, caido) {
                        if !esperando_juego {
                            esperando_juego = true;
                            println!(
                                "Detección automática: el juego de la partida {:?} se ha caído con la partida en curso; se espera a que vuelva (máx. {} s).",
                                partida,
                                crate::lcu::MAX_ESPERA_RECONEXION.as_secs()
                            );
                            // Lo que se teclee o clique sin juego no es de la partida.
                            ult_state.counting.store(false, Ordering::Relaxed);
                            training_state.active.store(false, Ordering::Relaxed);
                        }
                    } else if fin_lcu || close_grace_ticks >= 3 {
                        if fin_lcu {
                            println!("Detección automática: el cliente de League da la partida por terminada. Finalizando grabación...");
                        } else if esperando_juego {
                            println!(
                                "Detección automática: el juego no ha vuelto tras {:.0} s (fase del cliente {:?}). Finalizando grabación...",
                                caido.as_secs_f64(),
                                crate::lcu::status().phase
                            );
                        } else {
                            println!("Detección automática: La API no responde. Finalizando grabación...");
                        }
                        // Lo que se esperó pasada la gracia no es partida: fuera de la
                        // duración y del vídeo. Sin espera es cero, como siempre.
                        let sobra = caido.saturating_sub(Duration::from_secs(3));
                        let snaps = cam_presses.iter().map(|c| c.t).collect::<Vec<_>>();
                        persist_awareness(&app, &active_match, &training_state, &mut snapshots, &mut cam_presses, &mut metro, last_game_time).await;
                        finalize_match(&app, &recorder_state, &active_match, &ult_state, game_start_time, snaps, Fin::SinJuego { sobra }).await;
                        session_active = false;
                        awaiting_new_game = false;
                        close_grace_ticks = 0;
                        caido_desde = None;
                        esperando_juego = false;
                    } else {
                        println!("Detección automática: La API del juego no responde (Ticks de gracia: {}/3)", close_grace_ticks);
                    }
                } else if !lol_running && !session_active {
                    // El juego/cliente se cerró del todo: listos para una nueva partida.
                    awaiting_new_game = false;
                    close_grace_ticks = 0;
                } else if session_active {
                    close_grace_ticks = 0;
                    if let Some(desde) = caido_desde.take() {
                        if std::mem::take(&mut esperando_juego) {
                            let hueco = desde.elapsed().as_secs_f64();
                            println!("Detección automática: el juego ha vuelto tras {hueco:.0} s; sigue la misma partida.");
                            *active_match.sin_juego.lock().await += hueco;
                            // Lo que se tecleó o clicó con el juego caído no es de la partida.
                            training_state.drain_presses();
                            ult_state.presses.lock().unwrap().clear();
                            ult_state.mouse_events.lock().unwrap().clear();
                            ult_state.counting.store(true, Ordering::Relaxed);
                            training_state.active.store(true, Ordering::Relaxed);
                            // El juego que vuelve es otro proceso: numera sus sucesos desde
                            // cero y puede repetir los de antes de la caída, que ya están
                            // guardados y se reconocen por la hora de partida.
                            last_event_id = -1;
                            sucesos_hasta = ultimo_t_suceso;
                        }
                    }

                    {
                        let mut lcu_game = active_match.lcu_game.lock().await;
                        if lcu_game.is_none() {
                            *lcu_game = crate::lcu::partida_en_curso();
                            if let Some(p) = lcu_game.as_ref() {
                                println!(
                                    "LCU: partida {} (cola {:?}, {:?})",
                                    p.game_id, p.queue_id, p.platform_id
                                );
                            }
                        }
                    }

                    // ¿Sigue grabando de verdad? `is_recording` refleja la intención;
                    // el servidor sabe si el output se cayó (encoder que revienta,
                    // disco lleno a media partida, el propio libobs muriéndose).
                    liveness_ticks += 1;
                    if liveness_ticks >= 5 {
                        liveness_ticks = 0;
                        let esperabamos_video = *active_match.has_video.lock().await;
                        if esperabamos_video && !death_reported {
                            // `None` = no se pudo preguntar; eso NO es prueba de
                            // muerte y no marca la sesión sin vídeo.
                            if let Some(st) = crate::recorder::probe_status(&recorder_state) {
                                if !st.recording {
                                    death_reported = true;
                                    *active_match.has_video.lock().await = false;
                                    eprintln!("La grabación se detuvo sola a media partida.");
                                    emit_recorder_alert(
                                        &app,
                                        "stopped_unexpectedly",
                                        "Recording stopped on its own; the rest of the game has no video",
                                        None,
                                    );
                                }
                            }
                        }
                    }

                    // Cargar (en diferido) el contexto de la partida si aún no lo tenemos:
                    // campeón, nombre de invocador, equipo y el mapa de equipos de todos los jugadores.
                    let current_champ = active_match.champion.lock().await.clone();
                    if current_champ == "Unknown" {
                        if let Ok(ctx) = api_client.get_game_context().await {
                            println!("Detección diferida: {} ({}), equipo {}", ctx.active_player, ctx.champion, ctx.team);
                            *active_match.champion.lock().await = ctx.champion;
                            *active_match.active_player.lock().await = ctx.active_player;
                            *active_match.player_team.lock().await = ctx.team;
                            let mut map = active_match.team_map.lock().await;
                            map.clear();
                            for (name, team) in ctx.players {
                                map.insert(strip_tag(&name), team);
                            }
                        }
                    }

                    // Actualizar el tiempo de juego (el nivel de la R ya no se usa:
                    // la detección de ultimate se retiró, ver `ultimate.rs`).
                    // El reloj de la partida no va hacia atrás. Si lo hace es un juego que
                    // vuelve de una caída y sigue en la pantalla de carga (~0): esa
                    // lectura no vale ni para el reloj ni para el APM.
                    if let Some((gt, _r_level, oro)) = api_client
                        .get_live_state()
                        .await
                        .ok()
                        .filter(|(gt, ..)| *gt >= last_game_time)
                    {
                        let mut offset_guard = active_match.game_time_offset.lock().await;
                        // El reloj de /allgamedata se queda clavado en ~0 (pero no en 0 exacto)
                        // mientras dura la pantalla de carga. Con `gt > 0.0` el offset se fijaba
                        // ahí, ANTES de que la partida empezara, y todos los eventos quedaban
                        // adelantados lo que hubiese durado la carga (medido: hasta ~1:45).
                        // Esperamos a que el reloj corra de verdad: mientras corre,
                        // `gt - tiempo_de_vídeo` es constante, así que fijarlo unos segundos
                        // más tarde no resta ni un ápice de precisión.
                        if offset_guard.is_none() && gt >= GAME_CLOCK_RUNNING_SECS {
                            let rec_start = active_match.recording_start.lock().await;
                            if let Some(start) = *rec_start {
                                let video_time = std::time::Instant::now().saturating_duration_since(start).as_secs_f64();
                                *offset_guard = Some(gt - video_time);
                                println!("Calculado game_time_offset: {}", gt - video_time);
                            }
                        }

                        last_game_time = gt;
                        last_game_time_at = std::time::Instant::now();
                        // Muestrear el contador de acciones para el APM.
                        let actions = ult_state.actions.load(Ordering::Relaxed);
                        active_match.apm_samples.lock().await.push((gt, actions));
                        // Tu oro, segundo a segundo: de dónde sale, con cuánto
                        // vuelves a base y con cuánto mueres. Ver `gold.rs`.
                        if let Some(oro) = oro {
                            let mut g = active_match.gold_samples.lock().await;
                            if gt > 0.0 && g.last().is_none_or(|(t, _)| gt > *t) {
                                g.push((gt, oro));
                            }
                        }
                    }

                    // --- Entrenamiento de cámara ---
                    // Pulsaciones de las teclas de cámara aliada, pasadas a tiempo de juego.
                    for (inst, role) in training_state.drain_presses() {
                        let ago = last_game_time_at.saturating_duration_since(inst).as_secs_f64();
                        cam_presses.push(CameraPress {
                            t: (last_game_time - ago).max(0.0),
                            role,
                        });
                    }
                    
                    // --- Uso de Ultimate ---
                    let presses: Vec<std::time::Instant> = {
                        let mut guard = ult_state.presses.lock().unwrap();
                        guard.drain(..).collect()
                    };
                    if !presses.is_empty() {
                        let mut ult_events = Vec::new();
                        for p in presses {
                            let ago = last_game_time_at.saturating_duration_since(p).as_secs_f64();
                            let gt = (last_game_time - ago).max(0.0);
                            // Debouncing de 8s para evitar flood
                            if gt - last_ult_time < 8.0 { continue; } 
                            last_ult_time = gt;
                            ult_events.push(MatchEvent::plain(
                                "Ultimate",
                                Some("R"),
                                gt,
                                "Ultimate (R)".to_string(),
                            ));
                        }
                        if !ult_events.is_empty() {
                            active_match.events.lock().await.extend(ult_events);
                        }
                    }

                    // Metrónomo: pedir el siguiente aliado o resolver el aviso anterior.
                    match metro.tick(last_game_time, &cam_presses, &cam_looks) {
                        Some(MetronomeEvent::Prompt { role, key, window_secs }) => {
                            let _ = app.emit(
                                "metronome_prompt",
                                serde_json::json!({ "role": role, "key": key, "window_secs": window_secs }),
                            );
                        }
                        Some(MetronomeEvent::Ack { ok, role, latency_ms }) => {
                            let _ = app.emit(
                                "metronome_ack",
                                serde_json::json!({ "ok": ok, "role": role, "latency_ms": latency_ms }),
                            );
                        }
                        None => {}
                    }

                    // Foto del estado de los 10 jugadores cada N segundos: es la fuente de
                    // verdad con la que luego se corrige el quiz de awareness.
                    if tcfg.awareness_quiz_enabled
                        && last_game_time - last_snapshot_time
                            >= tcfg.snapshot_interval_secs.max(1) as f64
                    {
                        if let Ok(raw) = api_client.get_allgamedata().await {
                            let active_name = active_match.active_player.lock().await.clone();
                            let active_norm = strip_tag(&active_name);
                            if let Some(snap) =
                                awareness::snapshot_from_allgamedata(&raw, &active_norm)
                            {
                                // Sin saber quiénes somos no podemos distinguir aliados de
                                // enemigos: mejor descartar la foto que guardar una inútil.
                                if snap.players.iter().any(|p| p.is_self) {
                                    last_snapshot_time = snap.t;
                                    snapshots.push(snap);
                                }
                            }
                        }
                    }

                    // Nuevo: Procesar eventos del ratón
                    let raw_mouse_events = {
                        let mut guard = ult_state.mouse_events.lock().unwrap();
                        guard.drain(..).collect::<Vec<_>>()
                    };
                    if !raw_mouse_events.is_empty() {
                        let mut me_guard = active_match.mouse_events.lock().await;
                        let rec_start_guard = active_match.recording_start.lock().await;
                        if let Some(rec_start) = *rec_start_guard {
                            // `game_time_offset` guarda `t_partida - t_vídeo`, así que
                            // sumarlo lleva un instante del vídeo al reloj de la partida,
                            // que es en el que trabaja el metrónomo.
                            let desfase = active_match.game_time_offset.lock().await.unwrap_or(0.0);
                            // El rectángulo del minimapa se calcula UNA vez por
                            // tanda, no por clic: la config es un fichero en disco.
                            let rect_minimapa = crate::camera_input::Calibracion::actual().rect_para(
                                espacio_raton.0 as f64,
                                espacio_raton.1 as f64,
                                active_match.hud_settings.lock().await.as_ref(),
                            );
                            for (inst, x, y, evt_str) in raw_mouse_events {
                                // Usamos el instante relativo al momento en que empezó el video
                                let gt = inst.saturating_duration_since(rec_start).as_secs_f64();
                                if evt_str == "left_click" {
                                    if let Some(carril) = crate::camera_input::lane_of_click(
                                        x,
                                        y,
                                        espacio_raton.0 as f64,
                                        espacio_raton.1 as f64,
                                        rect_minimapa,
                                    ) {
                                        cam_looks.push((gt + desfase, carril));
                                    }
                                }
                                me_guard.push(MouseEventData {
                                    t: gt,
                                    x,
                                    y,
                                    evt: evt_str,
                                });
                            }
                        }
                    }

                    // Polling de eventos de la partida.
                    let active_name = active_match.active_player.lock().await.clone();
                    let player_team = active_match.player_team.lock().await.clone();
                    let team_map = active_match.team_map.lock().await.clone();
                    let game_time_offset = active_match.game_time_offset.lock().await.unwrap_or(0.0);
                    let mut game_ended = false;
                    if let Ok(lol_events) = api_client.get_events().await {
                        let mut new_events = Vec::new();
                        for ev in lol_events {
                            if ev.event_id > last_event_id {
                                last_event_id = ev.event_id;
                                if !suceso_nuevo(&ev.event_name, ev.event_time, sucesos_hasta, ultimo_t_suceso) {
                                    continue;
                                }
                                ultimo_t_suceso = ultimo_t_suceso.max(ev.event_time);
                                if let Some(mapped) = map_lol_event(&ev, &active_name, &player_team, &team_map, game_time_offset) {
                                    if mapped.r#type == "GameEnd" {
                                        game_ended = true;
                                    }
                                    new_events.push(mapped);
                                }
                            }
                        }
                        if !new_events.is_empty() {
                            active_match.events.lock().await.extend(new_events);
                        }
                    }

                    // La partida terminó (cayó el Nexo): detener YA en vez de esperar a que
                    // muera la API durante la pantalla de victoria/derrota (~15s de más).
                    if game_ended {
                        println!("Detección automática: evento GameEnd recibido. Finalizando grabación de inmediato.");
                        let snaps = cam_presses.iter().map(|c| c.t).collect::<Vec<_>>();
                        persist_awareness(&app, &active_match, &training_state, &mut snapshots, &mut cam_presses, &mut metro, last_game_time).await;
                        finalize_match(&app, &recorder_state, &active_match, &ult_state, game_start_time, snaps, Fin::SinJuego { sobra: Duration::ZERO }).await;
                        session_active = false;
                        awaiting_new_game = true;
                    } else if ultimo_guardado.elapsed() >= crate::recuperacion::GUARDAR_CADA {
                        // Lo recogido hasta aquí, a disco: si la app muere, es lo que queda.
                        ultimo_guardado = std::time::Instant::now();
                        let segundos = (Local::now() - game_start_time).num_milliseconds() as f64 / 1000.0;
                        let teclas = cam_presses.iter().map(|c| c.t).collect();
                        let estado = estado_de(&active_match, game_start_time, segundos, teclas).await;
                        let entrenamiento = AwarenessRecord {
                            match_id: estado.id.clone(),
                            date: estado.fecha.clone(),
                            champion: estado.champion.clone(),
                            duration_secs: last_game_time,
                            snapshots: std::mem::take(&mut snapshots),
                            camera_presses: std::mem::take(&mut cam_presses),
                            metronome: std::mem::take(&mut metro.results),
                            ..Default::default()
                        };
                        crate::recuperacion::guardar(
                            &estado,
                            &active_match.mouse_events.lock().await,
                            Some(&entrenamiento),
                        );
                        // Prestados, no copiados: son casi 1 MB al final de la partida.
                        snapshots = entrenamiento.snapshots;
                        cam_presses = entrenamiento.camera_presses;
                        metro.results = entrenamiento.metronome;
                    }
                }
            }
        });
    });
}

/// ¿Hay que guardar este suceso de la API del juego?
///
/// `hasta` es la hora de partida hasta la que ya está todo guardado (solo tras
/// la vuelta de un juego caído; si no, menos infinito) y `ultimo`, la del último
/// suceso visto en la sesión. Medido el 2026-10-20 en Práctica: el juego que
/// vuelve numera desde 0 y abre con su propio `GameStart` a la hora de la
/// reconexión (101 s), sin repetir los de antes. Ese `GameStart` no es el
/// inicio de la partida.
fn suceso_nuevo(nombre: &str, t: f64, hasta: f64, ultimo: f64) -> bool {
    t > hasta && !(nombre == "GameStart" && ultimo.is_finite())
}

/// Vuelca a disco lo recogido para el entrenamiento de cámara y deja de escuchar.
/// Se llama justo antes de finalizar la grabación, cuando `active_match` aún tiene
/// el id y el campeón de la partida que acaba de terminar.
async fn persist_awareness(
    app: &tauri::AppHandle,
    active_match: &Arc<ActiveMatchState>,
    training_state: &Arc<TrainingState>,
    snapshots: &mut Vec<GameSnapshot>,
    cam_presses: &mut Vec<CameraPress>,
    metro: &mut MetronomeRunner,
    duration_secs: f64,
) {
    training_state.active.store(false, Ordering::Relaxed);
    metro.stop();
    crate::overlay::hide(app);
    // Últimas pulsaciones que quedaran sin drenar en el buffer del listener.
    for (_, role) in training_state.drain_presses() {
        cam_presses.push(CameraPress { t: duration_secs, role });
    }

    if snapshots.is_empty() && cam_presses.is_empty() && metro.results.is_empty() {
        return;
    }
    let match_id = active_match.id.lock().await.clone();
    if match_id.is_empty() {
        snapshots.clear();
        cam_presses.clear();
        metro.results.clear();
        return;
    }

    let record = AwarenessRecord {
        match_id,
        date: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        champion: active_match.champion.lock().await.clone(),
        duration_secs,
        snapshots: std::mem::take(snapshots),
        camera_presses: std::mem::take(cam_presses),
        metronome: std::mem::take(&mut metro.results),
        pending_quiz: None,
        results: Vec::new(),
    };
    if let Err(e) = awareness::save_record(&record) {
        eprintln!("Entrenamiento: no se pudo guardar el registro de awareness: {}", e);
    }
}

/// Por qué se cierra la grabación.
enum Fin {
    /// La partida acabó o el juego se cerró.
    ///
    /// `sobra` es el final de la grabación que ya no es partida: lo que se esperó
    /// a un juego caído que no volvió. No cuenta en la duración, y el recorte de
    /// las salidas bruscas lo quita del vídeo.
    SinJuego { sobra: Duration },
    /// Se cierra la app con la partida en marcha. El vídeo llega hasta el último
    /// segundo de juego (no hay escritorio que recortar) y no hay tiempo de
    /// sincronizar: eso lo hace el siguiente arranque.
    AppCerrada,
}

/// Lo recogido hasta ahora de la partida, salvo la estela (que es lo que pesa).
async fn estado_de(
    active_match: &ActiveMatchState,
    inicio: chrono::DateTime<Local>,
    segundos: f64,
    teclas_camara: Vec<f64>,
) -> Estado {
    let lcu = active_match.lcu_game.lock().await.clone();
    Estado {
        id: active_match.id.lock().await.clone(),
        manual: false,
        champion: active_match.champion.lock().await.clone(),
        active_player: active_match.active_player.lock().await.clone(),
        fecha: inicio.format("%Y-%m-%d %H:%M:%S").to_string(),
        segundos,
        events: active_match.events.lock().await.clone(),
        apm_samples: active_match.apm_samples.lock().await.clone(),
        gold_samples: active_match.gold_samples.lock().await.clone(),
        teclas_camara,
        game_time_offset: *active_match.game_time_offset.lock().await,
        sin_juego: *active_match.sin_juego.lock().await,
        // Resolución del escritorio: es el espacio en el que `rdev` da las coordenadas
        // del ratón, y el reproductor lo necesita para escalar bien la estela.
        mouse_space: crate::ultimate::mouse_coordinate_space(),
        hud_settings: active_match.hud_settings.lock().await.clone(),
        game_id: lcu.as_ref().map(|p| p.game_id),
        queue_id: lcu.as_ref().and_then(|p| p.queue_id),
        platform_id: lcu.and_then(|p| p.platform_id),
    }
}

/// Detiene la grabación, calcula los metadatos finales (duración, resultado, APM) y los guarda.
/// Si no hubo evento GameEnd de Riot (p.ej. salida brusca), añade un marcador de fin.
async fn finalize_match(
    app: &tauri::AppHandle,
    recorder_state: &Arc<RecorderState>,
    active_match: &Arc<ActiveMatchState>,
    ult_state: &Arc<UltState>,
    game_start_time: chrono::DateTime<Local>,
    camera_snaps: Vec<f64>,
    fin: Fin,
) {
    let (sobra, app_cerrada) = match fin {
        Fin::SinJuego { sobra } => (sobra, false),
        Fin::AppCerrada => (Duration::ZERO, true),
    };
    let is_auto = *active_match.is_auto_recording.lock().await;
    // El error de `stop` ya no se tira: si el servidor no cerró la grabación, el
    // mp4 puede estar a medias o no existir, y eso lo tiene que saber el usuario.
    let fallo_al_parar = stop_recording(recorder_state).err();
    if let Some(e) = &fallo_al_parar {
        eprintln!("La grabación no cerró limpiamente: {e}");
    }
    crate::storage::check_storage_quota();
    ult_state.counting.store(false, Ordering::Relaxed);
    crate::minimap::acaba_partida();
    if !is_auto {
        active_match.en_curso.store(false, Ordering::SeqCst);
        return;
    }

    let duration =
        ((Local::now() - game_start_time).num_seconds() as f64 - sobra.as_secs() as f64).max(0.0);
    let estado = estado_de(active_match, game_start_time, duration, camera_snaps).await;
    let match_id = estado.id.clone();
    if match_id.is_empty() {
        return;
    }

    let mut final_duration = duration;
    let match_id_str = match_id.clone();
    let dir = crate::storage::get_match_dir(&match_id_str);

    let final_path = dir.join(format!("{}.mp4", match_id_str));

    // Si la partida se cerró abruptamente (sin GameEnd de la API), descontamos 10 segundos
    // y recortamos físicamente el video para que no se vea el escritorio.
    if !estado.tiene_final() && !app_cerrada {
        final_duration = (duration - 10.0).max(1.0);

        // Esperamos un momento a que ffmpeg libere el archivo tras el kill()
        std::thread::sleep(std::time::Duration::from_millis(1500));

        if final_path.exists() {
            rehacer_video(&crate::proc::ffmpeg(app), &final_path, Some(final_duration));
        }
    }

    // La grabación puede no existir: nunca arrancó, murió a media partida, o el
    // recorte se quedó sin fichero. En ese caso el metadata se guarda IGUAL —los
    // eventos, el APM y el entrenamiento valen por sí solos— pero con la ruta de
    // vídeo vacía, para que el frontend pueda explicar por qué no hay reproductor.
    let habia_video = *active_match.has_video.lock().await;
    let video_path = video_path_si_sirve(&final_path);
    if video_path.is_empty() {
        let detalle = fallo_al_parar.clone().or_else(|| {
            Some(if habia_video {
                "the recording file is missing or empty".to_string()
            } else {
                "the recording never started".to_string()
            })
        });
        eprintln!(
            "Partida {} sin vídeo utilizable ({}).",
            match_id,
            detalle.clone().unwrap_or_default()
        );
        emit_recorder_alert(
            &app,
            if habia_video {
                "stopped_unexpectedly"
            } else {
                "start_failed"
            },
            "This game was saved without video",
            detalle,
        );
    }

    let estela = std::mem::take(&mut *active_match.mouse_events.lock().await);
    let mut metadata = estado.metadata(estela, duration, final_duration, video_path);

    let guardada = crate::recuperacion::guardar_partida(&mut metadata, &estado);
    active_match.en_curso.store(false, Ordering::SeqCst);
    match guardada {
        Ok(_) => {
            println!("Metadatos guardados con éxito para la partida {}", match_id);
            crate::recuperacion::guardada(&match_id, &estado.active_player);
            if app_cerrada {
                return;
            }
            // Solo hace algo si el servidor de grabación se murió a media partida.
            {
                let (ffmpeg, mp4) = (crate::proc::ffmpeg(app), final_path.clone());
                tokio::task::spawn_blocking(move || {
                    crate::recuperacion::compactar_si_cortado(&ffmpeg, &mp4, || false)
                });
            }
            // Sincronización con Riot en segundo plano, y la interfaz enterada de
            // las dos puntas: guardada (aviso de progreso) y analizada (abrirla).
            // Con el gameId del cliente se pide la partida exacta en cuanto el
            // cliente la da por acabada; si Riot aún no la ha publicado, se
            // reintenta. Ver `sincronizar_tras_partida`.
            emit_post_game(app, PostGame::analizando(&match_id));
            let match_id_for_riot = match_id.clone();
            let active_player_for_riot = estado.active_player.clone();
            let id_exacto = crate::riot_api::tiene_id_exacto(&metadata);
            let app_for_riot = app.clone();
            tokio::spawn(async move {
                let r = sincronizar_tras_partida(&match_id_for_riot, &active_player_for_riot, id_exacto).await;
                match &r {
                    Ok(_) => println!("Sincronización con Riot API completada para {match_id_for_riot}"),
                    Err(e) => eprintln!("Error al sincronizar con Riot API: {e}"),
                }
                // Al plan del coach antes de avisar: quien abra la partida ya
                // ve el plan al día. Sólo se analiza esta partida.
                if let Ok(m) = &r {
                    let m = m.clone();
                    let _ = tokio::task::spawn_blocking(move || crate::coach_plan::al_sincronizar(&m)).await;
                }
                emit_post_game(&app_for_riot, PostGame::listo(&match_id_for_riot, &r));
                // Con los datos de Riot ya se puede medir con el vídeo.
                if r.is_ok() {
                    crate::minimap::analizar_sola(&app_for_riot);
                }
                crate::recuperacion::cerrar_sincronizacion(&match_id_for_riot, &r);
            });

            // Trigger Dataset Generation si está activo
            let app_config = crate::storage::load_config();
            if app_config.auto_dataset_generator {
                let video_path = metadata.video_path.clone();
                let meta_clone = metadata.clone();
                let dataset_dir = std::path::Path::new(&app_config.save_directory).join("dataset");
                let app_for_dataset = app.clone();
                tokio::spawn(async move {
                    println!("Generando auto-dataset para partida {}...", meta_clone.id);
                    // Extract ~100 clicks
                    if let Err(e) = crate::dataset_generator::generate_dataset(&app_for_dataset, &video_path, &meta_clone, &dataset_dir, 100).await {
                        eprintln!("Error generando dataset: {}", e);
                    } else {
                        println!("Auto-dataset generado para {}", meta_clone.id);
                    }
                });
            }
        }
        Err(e) => eprintln!("Error al guardar los metadatos de la partida: {}", e),
    }
}

/// Vuelve a escribir la grabación sustituyendo el fichero original, sin recodificar:
/// recortada a `segundos`, o entera para rehacerle el índice.
///
/// La regla es una: **nunca perder la grabación**. La versión anterior borraba el
/// original y luego renombraba el recorte encima; si ese renombrado fallaba (el
/// antivirus con el fichero abierto, el disco lleno justo ahí), la partida entera
/// desaparecía. Y las tres ramas de fallo iban con `let _ =`, así que no quedaba
/// ni rastro de por qué.
///
/// Ahora el original se aparta a un `.orig` y solo se borra cuando el recorte ya
/// ocupa su sitio; si algo se tuerce, vuelve.
pub fn rehacer_video(ffmpeg: &str, final_path: &std::path::Path, segundos: Option<f64>) {
    let tmp_path = final_path.with_extension("trim.mp4");
    let backup_path = final_path.with_extension("orig.mp4");
    let _ = std::fs::remove_file(&tmp_path);

    let mut cmd = std::process::Command::new(ffmpeg);
    // Una grabación cortada acaba a mitad de un fotograma. Sin descartarlo, ffmpeg escribe
    // un mp4 que no abre nadie (suma el código de error al tamaño del mdat) y sale con 0.
    cmd.args(["-fflags", "+discardcorrupt"]).arg("-i").arg(final_path);
    if let Some(s) = segundos {
        cmd.args(["-t", &s.to_string()]);
    }
    cmd.args(["-c", "copy"]).arg(&tmp_path);
    let salida = crate::proc::hide_console(&mut cmd).output();

    match salida {
        Err(e) => {
            eprintln!("Recorte final: no se pudo ejecutar ffmpeg ({e}); se deja la grabación entera.");
            return;
        }
        Ok(out) if !out.status.success() => {
            eprintln!(
                "Recorte final: ffmpeg salió con {} ; se deja la grabación entera.\n{}",
                out.status,
                String::from_utf8_lossy(&out.stderr)
                    .lines()
                    .rev()
                    .take(5)
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            let _ = std::fs::remove_file(&tmp_path);
            return;
        }
        Ok(_) => {}
    }

    // ffmpeg puede salir con 0 y dejar un fichero vacío o roto (entrada corrupta).
    if crate::recuperacion::estado_mp4(&tmp_path) != crate::recuperacion::Mp4::Entero {
        eprintln!("Recorte final: el resultado no es un vídeo entero; se deja la grabación como está.");
        let _ = std::fs::remove_file(&tmp_path);
        return;
    }

    let _ = std::fs::remove_file(&backup_path);
    if let Err(e) = std::fs::rename(final_path, &backup_path) {
        eprintln!("Recorte final: no se pudo apartar el original ({e}); se deja como está.");
        let _ = std::fs::remove_file(&tmp_path);
        return;
    }
    if let Err(e) = std::fs::rename(&tmp_path, final_path) {
        eprintln!("Recorte final: no se pudo poner el recorte en su sitio ({e}); se restaura el original.");
        if let Err(e2) = std::fs::rename(&backup_path, final_path) {
            // Lo peor que puede pasar: el original está en `.orig.mp4` y hay que
            // decirlo bien alto, porque el vídeo SIGUE AHÍ.
            eprintln!(
                "Recorte final: tampoco se pudo restaurar ({e2}). La grabación intacta está en {}",
                backup_path.display()
            );
        }
        let _ = std::fs::remove_file(&tmp_path);
        return;
    }
    let _ = std::fs::remove_file(&backup_path);
}

/// Calcula el APM promedio y la serie de APM por minuto a partir de muestras
/// (tiempo_de_vídeo, acciones_acumuladas).
///
/// `sin_juego`: segundos del vídeo en los que el juego estaba caído y la sesión
/// le esperaba. La serie los enseña como lo que fueron (cero acciones), pero la
/// media es por minuto de partida y no los cuenta.
pub fn compute_apm(samples: &[(f64, u64)], duration: f64, sin_juego: f64) -> (f64, Vec<f64>) {
    if samples.len() < 2 || duration <= 0.0 {
        return (0.0, Vec::new());
    }
    // Cuenta acumulada de acciones en un tiempo de juego dado (interpolación lineal).
    let count_at = |t: f64| -> f64 {
        if t <= samples[0].0 {
            return samples[0].1 as f64;
        }
        if t >= samples[samples.len() - 1].0 {
            return samples[samples.len() - 1].1 as f64;
        }
        for w in samples.windows(2) {
            let (t0, c0) = w[0];
            let (t1, c1) = w[1];
            if t >= t0 && t <= t1 {
                if (t1 - t0).abs() < f64::EPSILON {
                    return c1 as f64;
                }
                let frac = (t - t0) / (t1 - t0);
                return c0 as f64 + frac * (c1 as f64 - c0 as f64);
            }
        }
        samples[samples.len() - 1].1 as f64
    };

    let total_actions = samples[samples.len() - 1].1 as f64;
    let minutes = ((duration - sin_juego) / 60.0).max(1.0 / 60.0);
    let avg = total_actions / minutes;

    // Serie fina y suave: N puntos equiespaciados, APM con ventana deslizante de 20s.
    // Esto produce una curva con subidas y bajadas claras (no una línea plana).
    let n: usize = ((duration / 8.0) as usize).clamp(10, 200);
    let window = 20.0_f64;
    let mut series = Vec::with_capacity(n);
    for i in 0..n {
        let t = duration * (i as f64) / ((n - 1) as f64);
        let a = (t - window / 2.0).max(0.0);
        let b = (t + window / 2.0).min(duration);
        let span_min = ((b - a) / 60.0).max(f64::EPSILON);
        let actions = count_at(b) - count_at(a);
        series.push((actions / span_min).max(0.0));
    }
    (avg, series)
}

#[cfg(test)]
mod post_game_tests {
    use super::*;

    #[test]
    fn analizando_no_lleva_estado() {
        let v = serde_json::to_value(PostGame::analizando("match_1")).unwrap();
        assert_eq!(v, serde_json::json!({ "match_id": "match_1", "stage": "analyzing" }));
    }

    #[test]
    fn listo_segun_la_sincronizacion() {
        let sincronizada = MatchMetadata {
            riot_match_id: Some("LA1_1".into()),
            ..Default::default()
        };
        let ok = PostGame::listo("m", &Ok(sincronizada));
        assert_eq!((ok.stage, ok.status, ok.reason), ("ready", Some("ok"), None));

        // Contestó sin partida: el Riot ID no está entre los diez.
        let sin = PostGame::listo("m", &Ok(MatchMetadata::default()));
        assert_eq!((sin.status, sin.reason), (Some("error"), Some("not_found")));

        let motivo = |e: String| PostGame::listo("m", &Err(e)).reason;
        assert_eq!(motivo(crate::riot_api::SYNC_SIN_CLAVE.into()), Some("no_key"));
        assert_eq!(motivo(format!("{} el Riot ID «x» no trae etiqueta", crate::riot_api::SYNC_SIN_ETIQUETA)), Some("no_tag"));
        assert_eq!(motivo(format!("{} LA1_1 todavía no está publicada", crate::riot_api::SYNC_PENDIENTE)), Some("not_published"));

        let otro = PostGame::listo("m", &Err("HTTP 503".into()));
        assert_eq!((otro.reason, otro.detail.as_deref()), (Some("failed"), Some("HTTP 503")));
        let v = serde_json::to_value(otro).unwrap();
        assert_eq!(v["status"], "error");
    }
}

#[cfg(test)]
mod apm_tests {
    use super::compute_apm;

    /// 10 min de vídeo con 1 acción por segundo, salvo un hueco de 2 min (de 4:00
    /// a 6:00) con el juego caído: la sesión no cuenta y no hay muestras.
    fn con_hueco() -> Vec<(f64, u64)> {
        let mut s = Vec::new();
        let mut acciones = 0;
        for t in 0..=600u64 {
            if (240..360).contains(&t) {
                continue;
            }
            s.push((t as f64, acciones));
            if !(239..360).contains(&t) {
                acciones += 1;
            }
        }
        s
    }

    #[test]
    fn la_media_no_cuenta_el_tiempo_sin_juego() {
        let s = con_hueco();
        // 480 acciones en 8 minutos de partida: 60 por minuto, no 48.
        let (sin_descontar, _) = compute_apm(&s, 600.0, 0.0);
        let (descontando, serie) = compute_apm(&s, 600.0, 120.0);
        assert!((sin_descontar - 48.0).abs() < 0.5, "{sin_descontar}");
        assert!((descontando - 60.0).abs() < 0.5, "{descontando}");
        // La serie sigue cubriendo el vídeo entero y enseña el hueco a cero.
        let n = serie.len();
        assert_eq!(n, 75);
        assert!(serie[n / 2] < 1.0, "{}", serie[n / 2]);
        assert!((serie[n / 4] - 60.0).abs() < 1.0, "{}", serie[n / 4]);
    }
}

#[cfg(test)]
mod sucesos_tras_la_vuelta_tests {
    use super::suceso_nuevo;

    const NADA: f64 = f64::NEG_INFINITY;

    #[test]
    fn una_partida_normal_lo_guarda_todo() {
        assert!(suceso_nuevo("GameStart", 0.0, NADA, NADA));
        assert!(suceso_nuevo("ChampionKill", 312.4, NADA, 0.0));
    }

    #[test]
    fn el_game_start_del_juego_que_vuelve_no_es_el_inicio() {
        // Lo medido: antes de la caída solo GameStart@0; el juego que vuelve
        // abre con 0:GameStart@101.0.
        assert!(!suceso_nuevo("GameStart", 101.0, 0.0, 0.0));
        // Lo que pase después sí es de la partida.
        assert!(suceso_nuevo("ChampionKill", 140.0, 0.0, 0.0));
    }

    #[test]
    fn lo_de_antes_de_la_caida_no_se_repite() {
        assert!(!suceso_nuevo("ChampionKill", 85.0, 92.0, 92.0));
        assert!(!suceso_nuevo("DragonKill", 92.0, 92.0, 92.0));
    }

    #[test]
    fn si_cayo_antes_de_empezar_el_game_start_de_la_vuelta_vale() {
        assert!(suceso_nuevo("GameStart", 0.5, NADA, NADA));
    }
}
