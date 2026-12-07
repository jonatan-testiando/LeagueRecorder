use super::*;

#[tauri::command]
pub async fn export_clip(
    app: tauri::AppHandle,
    match_id: String,
    video_path: String,
    start_time: f64,
    duration: f64,
) -> Result<String, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/export_clip");
    let dir = crate::storage::get_match_dir(&match_id);
    let clip_id = format!(
        "{}_clip_{}",
        match_id,
        chrono::Local::now().format("%H%M%S")
    );
    let clip_path = dir.join(format!("{}.mp4", clip_id));

    cut_clip(&app, &video_path, start_time, duration, &clip_path)?;
    Ok(clip_path.to_string_lossy().to_string())
}

/// Recorta `[start_time, start_time + duration]` de `video_path` a `dest`.
///
/// Copia los streams tal cual (`-c copy`) en vez de recomprimir. Medido sobre una
/// grabación de 1440p60: 139 ms y 9,0 MB, frente a 1684 ms y 16,6 MB con
/// `libx264 -preset ultrafast` — 12x más rápido, 46% más pequeño y sin pérdida,
/// porque son los bits originales de NVENC. El reencode salía incluso MÁS grande
/// que el original: `ultrafast` comprime peor que el encoder de la grabación.
///
/// El corte es exacto en ambos extremos: ffmpeg busca el keyframe anterior pero
/// marca el inicio de presentación en el instante pedido (verificado comparando
/// hashes del primer y último fotograma contra el original). El contenedor arrastra
/// ese GOP de arranque oculto tras la edit list, que todos los reproductores basados
/// en Chromium respetan — incluidos el WebView de la app y los navegadores donde se
/// abren los clips subidos.
fn cut_clip(
    app: &tauri::AppHandle,
    video_path: &str,
    start_time: f64,
    duration: f64,
    dest: &std::path::Path,
) -> Result<(), String> {
    let output = crate::proc::hide_console(
        std::process::Command::new(crate::proc::ffmpeg(app)).args(&[
            "-ss",
            &start_time.to_string(),
            "-i",
            video_path,
            "-t",
            &duration.to_string(),
            "-c",
            "copy",
            "-movflags",
            "faststart",
            &dest.to_string_lossy(),
        ]),
    )
    .output()
    .map_err(|e| format!("Fallo al ejecutar ffmpeg: {}", e))?;

    if output.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&output.stderr);
        Err(format!("Error en ffmpeg: {}", err))
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct ClipMetadata {
    pub path: String,
    pub name: String,
    pub match_id: String,
    pub size: u64,
    pub favorite: bool,
}

/// Borra un recorte y todo lo que colgaba de él.
///
/// El estado que la UI enseña de un recorte —si es favorito, la nota, los
/// sucesos marcados— no vive en ningún índice: vive en el `.json` de al lado
/// (ver `get_all_clips` y `get_all_error_clips`, que lo releen del disco en
/// cada llamada). Así que borrar los dos ficheros ES refrescar el índice: la
/// siguiente llamada ya no lo ve.
///
/// `marca` distingue los dos tipos de recorte por su nombre, que es como los
/// distingue el resto del módulo.
fn borrar_recorte(path: &str, marca: &str) -> Result<(), String> {
    let ruta = std::path::Path::new(path);

    // Un `path` que llega del frontend es una cadena arbitraria, y esto borra.
    // El mismo corral que usa el servidor de vídeo, más la exigencia de que
    // parezca un recorte: nunca se puede llegar desde aquí a un vídeo de
    // partida, a un metadata ni a la config.
    if !crate::streamer::ruta_permitida(path) {
        return Err("That file is outside the app folders".to_string());
    }
    let nombre = ruta
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string();
    if !nombre.contains(marca) || !nombre.to_lowercase().ends_with(".mp4") {
        return Err("That file is not a clip".to_string());
    }

    std::fs::remove_file(ruta).map_err(|e| format!("Could not delete the clip: {e}"))?;
    // El sidecar es best-effort: si el vídeo ya no está, dejar el JSON huérfano
    // sería peor que no poder borrarlo, pero tampoco es motivo para fallar.
    let sidecar = ruta.with_extension("json");
    if sidecar.exists() {
        if let Err(e) = std::fs::remove_file(&sidecar) {
            log::warn!("no se pudo borrar el sidecar {}: {e}", sidecar.display());
        }
    }
    // La barra de disco lee de una caché de un minuto: sin esto el hueco
    // liberado no aparecía hasta el siguiente refresco.
    crate::storage::invalidate_disk_cache();
    Ok(())
}

/// Borra un recorte guardado (`<partida>_clip_N.mp4`) y su JSON.
#[tauri::command]
pub fn delete_clip(path: String) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/delete_clip");
    borrar_recorte(&path, "_clip_")
}

/// Borra un clip de error (`<partida>_error_N.mp4`) y su JSON, con la nota y
/// los sucesos que llevara dentro.
#[tauri::command]
pub fn delete_error_clip(path: String) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/delete_error_clip");
    borrar_recorte(&path, "_error_")
}

#[tauri::command]
pub async fn get_all_clips() -> Vec<ClipMetadata> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_all_clips");
    let mut clips = Vec::new();
    let root_dir = crate::storage::get_videos_dir();

    if let Ok(mut entries) = tokio::fs::read_dir(root_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            if entry.path().is_dir() {
                let match_id = entry.file_name().to_string_lossy().to_string();
                if let Ok(mut sub_entries) = tokio::fs::read_dir(entry.path()).await {
                    while let Ok(Some(sub_entry)) = sub_entries.next_entry().await {
                        let name = sub_entry.file_name().to_string_lossy().to_string();
                        if name.starts_with(&match_id)
                            && name.contains("_clip_")
                            && name.ends_with(".mp4")
                        {
                            let size = sub_entry.metadata().await.map(|m| m.len()).unwrap_or(0);
                            let json_path = sub_entry.path().with_extension("json");
                            let mut favorite = false;
                            if let Ok(content) = tokio::fs::read_to_string(&json_path).await {
                                if let Ok(meta) = serde_json::from_str::<ClipMetadata>(&content) {
                                    favorite = meta.favorite;
                                }
                            }
                            clips.push(ClipMetadata {
                                path: sub_entry.path().to_string_lossy().to_string(),
                                name,
                                match_id: match_id.clone(),
                                size,
                                favorite,
                            });
                        }
                    }
                }
            }
        }
    }
    // Los rescatados: recortes cuya partida se borró. El id de partida se saca
    // del nombre, que siempre lo lleva delante ("match_X_clip_N.mp4").
    let rescate = crate::storage::rescue_dir();
    if let Ok(mut entries) = tokio::fs::read_dir(rescate).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.ends_with(".mp4") || !name.contains("_clip_") {
                continue;
            }
            let match_id = name.split("_clip_").next().unwrap_or("").to_string();
            let size = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
            let json_path = entry.path().with_extension("json");
            let mut favorite = false;
            if let Ok(content) = tokio::fs::read_to_string(&json_path).await {
                if let Ok(meta) = serde_json::from_str::<ClipMetadata>(&content) {
                    favorite = meta.favorite;
                }
            }
            clips.push(ClipMetadata {
                path: entry.path().to_string_lossy().to_string(),
                name,
                match_id,
                size,
                favorite,
            });
        }
    }

    // Sort descending by name
    clips.sort_by(|a, b| b.name.cmp(&a.name));
    clips
}

#[tauri::command]
pub async fn toggle_clip_favorite(path: String) -> Result<bool, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/toggle_clip_favorite");
    let mp4_path = std::path::Path::new(&path);
    let json_path = mp4_path.with_extension("json");

    let mut meta = ClipMetadata {
        path: path.clone(),
        name: mp4_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string(),
        match_id: "".to_string(),
        size: 0,
        favorite: false,
    };

    if let Ok(content) = tokio::fs::read_to_string(&json_path).await {
        if let Ok(existing) = serde_json::from_str::<ClipMetadata>(&content) {
            meta = existing;
        }
    }

    meta.favorite = !meta.favorite;
    tokio::fs::write(
        &json_path,
        serde_json::to_string(&meta).map_err(|e| e.to_string())?,
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(meta.favorite)
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct ErrorEvent {
    pub id: String,
    pub time: f64,
    pub text: String,
    pub category: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct ErrorClipMetadata {
    pub path: String,
    pub name: String,
    pub match_id: String,
    pub size: u64,
    pub note: String,
    #[serde(default)]
    pub events: Vec<ErrorEvent>,
    /// Segundo del video de origen en que empieza el recorte.
    ///
    /// Faltaba: `export_error_clip` lo recibia como parametro y lo usaba para
    /// cortar, pero no lo guardaba. El resultado es que un error marcado perdia
    /// su posicion en la partida en cuanto se exportaba, y no habia forma de
    /// devolverlo a la linea de tiempo ni a la cola de revision.
    ///
    /// Los clips exportados antes de esto no lo llevan; de ahi el Option.
    #[serde(default)]
    pub start_time: Option<f64>,
    /// Marcado como visto en la cola de revision.
    ///
    /// Vive aqui y no en MatchEvent porque un error marcado no es un suceso de
    /// la partida: es un clip aparte con su propio JSON.
    #[serde(default)]
    pub reviewed: Option<bool>,
}

#[tauri::command]
pub async fn export_error_clip(
    app: tauri::AppHandle,
    match_id: String,
    video_path: String,
    start_time: f64,
    duration: f64,
    note: String,
) -> Result<String, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/export_error_clip");
    let dir = crate::storage::get_match_dir(&match_id);
    let error_id = format!(
        "{}_error_{}",
        match_id,
        chrono::Local::now().format("%H%M%S")
    );
    let error_path = dir.join(format!("{}.mp4", error_id));
    let json_path = dir.join(format!("{}.json", error_id));

    cut_clip(&app, &video_path, start_time, duration, &error_path)?;

    let meta = ErrorClipMetadata {
        path: error_path.to_string_lossy().to_string(),
        name: error_id.clone() + ".mp4",
        match_id: match_id.clone(),
        size: std::fs::metadata(&error_path).map(|m| m.len()).unwrap_or(0),
        note: note.clone(),
        events: Vec::new(),
        start_time: Some(start_time),
        reviewed: None,
    };
    let _ = tokio::fs::write(&json_path, serde_json::to_string(&meta).unwrap_or_default()).await;
    Ok(error_path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn get_all_error_clips() -> Vec<ErrorClipMetadata> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_all_error_clips");
    let mut errors = Vec::new();
    // Los dos directorios NO son un apaño heredado: los VOD analizados (`vod_*`) viven en
    // VODsReviews y las partidas grabadas en la raíz de vídeos (ver `get_match_dir`).
    let dirs = vec![crate::storage::get_videos_dir(), crate::storage::get_reviews_dir()];

    for root_dir in dirs {
        if let Ok(mut entries) = tokio::fs::read_dir(root_dir).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                if entry.path().is_dir() {
                    let match_id = entry.file_name().to_string_lossy().to_string();
                    if let Ok(mut sub_entries) = tokio::fs::read_dir(entry.path()).await {
                        while let Ok(Some(sub_entry)) = sub_entries.next_entry().await {
                            let name = sub_entry.file_name().to_string_lossy().to_string();
                            if name.contains("_error_") && name.ends_with(".mp4") {
                                // En la carpeta de rescatados el id de la partida
                                // ya no es el nombre del directorio: va delante
                                // en el propio fichero.
                                let match_id = if match_id == "recortes" {
                                    name.split("_error_").next().unwrap_or("").to_string()
                                } else {
                                    match_id.clone()
                                };
                                let size = sub_entry.metadata().await.map(|m| m.len()).unwrap_or(0);
                                let json_path = sub_entry.path().with_extension("json");
                                let mut note = String::new();
                                let mut events = Vec::new();
                                let mut start_time: Option<f64> = None;
                                let mut reviewed: Option<bool> = None;
                                if let Ok(content) = tokio::fs::read_to_string(&json_path).await {
                                    if let Ok(meta) = serde_json::from_str::<ErrorClipMetadata>(&content) {
                                        note = meta.note;
                                        events = meta.events;
                                        start_time = meta.start_time;
                                        reviewed = meta.reviewed;
                                    }
                                }
                                errors.push(ErrorClipMetadata {
                                    path: sub_entry.path().to_string_lossy().to_string(),
                                    name,
                                    match_id: match_id.clone(),
                                    size,
                                    note,
                                    start_time,
                                    reviewed,
                                    events,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    errors.sort_by(|a, b| b.name.cmp(&a.name));
    errors
}

/// Lee la metadata de un clip de error, o devuelve una recién inventada si el `.json` no existe
/// o no se puede parsear. La ausencia es un caso NORMAL: los clips de versiones anteriores se
/// grabaron sin `.json`, y la primera nota o el primer evento son justamente lo que lo crea.
async fn load_or_init_clip_meta(mp4_path: &std::path::Path) -> ErrorClipMetadata {
    let json_path = mp4_path.with_extension("json");
    if let Ok(content) = tokio::fs::read_to_string(&json_path).await {
        if let Ok(meta) = serde_json::from_str::<ErrorClipMetadata>(&content) {
            return meta;
        }
    }
    ErrorClipMetadata {
        path: mp4_path.to_string_lossy().to_string(),
        name: mp4_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string(),
        match_id: String::new(),
        size: tokio::fs::metadata(mp4_path)
            .await
            .map(|m| m.len())
            .unwrap_or(0),
        note: String::new(),
        events: Vec::new(),
            start_time: None,
        reviewed: None,
    }
}

/// Lee la metadata de un clip que DEBE existir ya. La usan editar y borrar eventos: si llegan
/// aquí es porque la UI acaba de listar ese evento, así que un `.json` ausente o corrupto es una
/// inconsistencia real y hay que decirlo, no fingir que se guardó.
async fn load_clip_meta(mp4_path: &std::path::Path) -> Result<ErrorClipMetadata, String> {
    let json_path = mp4_path.with_extension("json");
    let content = tokio::fs::read_to_string(&json_path)
        .await
        .map_err(|e| format!("No metadata found for {}: {e}", json_path.display()))?;
    serde_json::from_str::<ErrorClipMetadata>(&content)
        .map_err(|e| format!("Unreadable metadata in {}: {e}", json_path.display()))
}

/// Guarda la metadata junto al mp4 (mismo nombre, extensión `.json`).
async fn write_clip_meta(
    mp4_path: &std::path::Path,
    meta: &ErrorClipMetadata,
) -> Result<(), String> {
    let json_path = mp4_path.with_extension("json");
    let body = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
    tokio::fs::write(&json_path, body)
        .await
        .map_err(|e| format!("Could not save {}: {e}", json_path.display()))
}

/// Marca o desmarca un clip de error como revisado, para la cola de revision.
#[tauri::command]
pub async fn set_error_clip_reviewed(path: String, reviewed: bool) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/set_error_clip_reviewed");
    let mp4_path = std::path::Path::new(&path);
    let mut meta = load_clip_meta(mp4_path).await?;
    meta.reviewed = if reviewed { Some(true) } else { None };
    write_clip_meta(mp4_path, &meta).await
}

#[tauri::command]
pub async fn update_error_note(path: String, note: String) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/update_error_note");
    let mp4_path = std::path::Path::new(&path);
    let mut meta = load_or_init_clip_meta(mp4_path).await;
    meta.note = note;
    write_clip_meta(mp4_path, &meta).await
}

#[tauri::command]
pub async fn add_error_event(
    path: String,
    time: f64,
    text: String,
    category: String,
) -> Result<String, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/add_error_event");
    let mp4_path = std::path::Path::new(&path);
    let mut meta = load_or_init_clip_meta(mp4_path).await;

    let id = uuid::Uuid::new_v4().to_string();
    meta.events.push(ErrorEvent {
        id: id.clone(),
        time,
        text,
        category,
    });
    meta.events.sort_by(|a, b| {
        a.time
            .partial_cmp(&b.time)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    write_clip_meta(mp4_path, &meta).await?;
    Ok(id)
}

#[tauri::command]
pub async fn delete_error_event(path: String, event_id: String) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/delete_error_event");
    let mp4_path = std::path::Path::new(&path);
    let mut meta = load_clip_meta(mp4_path).await?;

    let before = meta.events.len();
    meta.events.retain(|e| e.id != event_id);
    if meta.events.len() == before {
        return Err(format!("Event {event_id} no longer exists in this clip"));
    }

    write_clip_meta(mp4_path, &meta).await
}

/// Edita una nota de un clip de error.
///
/// `time` es opcional y omitirlo deja el instante como estaba: mover una nota
/// exigía borrarla y volver a crearla, lo que le cambiaba el id (y con él
/// cualquier referencia que la UI tuviera abierta) y la hacía desaparecer un
/// instante de la lista. Con esto es una edición como las otras.
#[tauri::command]
pub async fn edit_error_event(
    path: String,
    event_id: String,
    text: String,
    category: String,
    time: Option<f64>,
) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/edit_error_event");
    let mp4_path = std::path::Path::new(&path);
    let mut meta = load_clip_meta(mp4_path).await?;

    // Antes se escribía el fichero aunque el evento no estuviera: la UI daba el cambio por
    // guardado y al recargar reaparecía el texto viejo.
    let Some(ev) = meta.events.iter_mut().find(|e| e.id == event_id) else {
        return Err(format!("Event {event_id} no longer exists in this clip"));
    };
    ev.text = text;
    ev.category = category;
    if let Some(t) = time {
        // Un tiempo absurdo (NaN, negativo) rompería el orden y la línea de
        // tiempo; se ignora en vez de guardarlo.
        if t.is_finite() && t >= 0.0 {
            ev.time = t;
        }
    }
    // El orden por tiempo lo mantiene `add_error_event` al insertar; moverlo
    // aquí lo rompería si no se reordenase también.
    meta.events.sort_by(|a, b| a.time.total_cmp(&b.time));

    write_clip_meta(mp4_path, &meta).await
}

/// Progreso de la subida de un clip. Se emite como evento `clip_upload_progress`.
///
/// `path` identifica de qué clip se habla (puede haber varias subidas en
/// marcha) y `total` viaja en cada aviso para que la UI no tenga que haber
/// visto el primero: entrar a la pestaña a mitad de subida sigue enseñando el
/// porcentaje bien.
#[derive(serde::Serialize, Clone)]
pub struct UploadProgress {
    pub path: String,
    pub sent: u64,
    pub total: u64,
}

fn emit_upload_progress(app: &tauri::AppHandle, path: &str, sent: u64, total: u64) {
    let _ = app.emit(
        "clip_upload_progress",
        UploadProgress { path: path.to_string(), sent, total },
    );
}

/// Sube un clip y devuelve un enlace directo reproducible.
///
/// `expiry`:
///   - "permanent" -> catbox.moe (permanente, hasta 200 MB, sirve desde files.catbox.moe)
///   - "1h" | "12h" | "24h" | "72h" -> litterbox (temporal, hasta 1 GB, sirve desde litter.catbox.moe)
///
/// Ambos servicios devuelven la URL del archivo como texto plano.
#[tauri::command]
pub async fn upload_clip(
    app: tauri::AppHandle,
    path: String,
    expiry: String,
) -> Result<String, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/upload_clip");
    use futures_util::StreamExt;

    let file = tokio::fs::File::open(&path)
        .await
        .map_err(|e| format!("Could not read the clip: {e}"))?;
    let total = file
        .metadata()
        .await
        .map(|m| m.len())
        .map_err(|e| format!("Could not read the clip: {e}"))?;
    let file_name = std::path::Path::new(&path)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();

    // El fichero ya no se carga entero en memoria: un recorte de catbox puede
    // llegar a 200 MB y uno de litterbox a 1 GB, y eso era un `Vec<u8>` de 1 GB
    // mientras durase la subida. Ahora se trocea y se va enviando.
    //
    // El progreso cuenta lo que sale hacia el cuerpo, no lo que confirma el
    // servidor; con la contrapresión de la conexión van casi a la par, y es lo
    // más cerca que se puede estar sin instrumentar el socket. Se emite cada 1%
    // o cada 256 KB (lo que sea mayor) para no ahogar al webview con eventos.
    let paso = (total / 100).max(256 * 1024);
    let (mut enviados, mut ultimo) = (0u64, 0u64);
    let app_ev = app.clone();
    let ruta_ev = path.clone();
    emit_upload_progress(&app, &path, 0, total);
    let cuerpo = tokio_util::io::ReaderStream::with_capacity(file, 64 * 1024).map(move |trozo| {
        if let Ok(t) = &trozo {
            enviados += t.len() as u64;
            if enviados - ultimo >= paso || enviados >= total {
                ultimo = enviados;
                emit_upload_progress(&app_ev, &ruta_ev, enviados, total);
            }
        }
        trozo
    });

    // Con longitud: sin ella reqwest usa `Transfer-Encoding: chunked`, y la API
    // de catbox lo rechaza.
    let part = multipart::Part::stream_with_length(reqwest::Body::wrap_stream(cuerpo), total)
        .file_name(file_name)
        .mime_str("video/mp4")
        .map_err(|_| "Could not set the upload mime type".to_string())?;

    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| format!("Could not build the HTTP client: {e}"))?;

    let (url, form) = if expiry == "permanent" {
        (
            "https://catbox.moe/user/api.php",
            multipart::Form::new()
                .text("reqtype", "fileupload")
                .part("fileToUpload", part),
        )
    } else {
        (
            "https://litterbox.catbox.moe/resources/internals/api.php",
            multipart::Form::new()
                .text("reqtype", "fileupload")
                .text("time", expiry)
                .part("fileToUpload", part),
        )
    };

    let res = client
        .post(url)
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("Could not reach the upload server: {e}"))?;

    let status = res.status();
    let body = res.text().await.map_err(|e| e.to_string())?;
    let body = body.trim().to_string();

    if status.is_success() && body.starts_with("https://") {
        Ok(body)
    } else if body.is_empty() {
        Err(format!("The upload server returned an error ({status})"))
    } else {
        Err(format!("Error al subir: {}", body))
    }
}

#[cfg(test)]
mod error_clip_tests {
    use super::*;

    /// Crea un mp4 de mentira en una carpeta temporal propia de cada test. No hace falta que sea
    /// un vídeo válido: estos comandos solo tocan el `.json` de al lado.
    fn temp_clip(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("leaguerec-test-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mp4 = dir.join("2026-01-01_error_0.mp4");
        std::fs::write(&mp4, b"no soy un video").unwrap();
        mp4
    }

    async fn add_one(mp4: &std::path::Path) -> String {
        add_error_event(
            mp4.to_string_lossy().to_string(),
            12.5,
            "ward mal puesto".to_string(),
            "vision".to_string(),
        )
        .await
        .expect("añadir un evento debería crear la metadata")
    }

    #[tokio::test]
    async fn anadir_crea_la_metadata_si_no_existe() {
        let mp4 = temp_clip("add");
        let id = add_one(&mp4).await;
        let meta = load_clip_meta(&mp4).await.expect("el .json debe existir ya");
        assert_eq!(meta.events.len(), 1);
        assert_eq!(meta.events[0].id, id);
    }

    #[tokio::test]
    async fn borrar_sin_metadata_es_error() {
        let mp4 = temp_clip("del-sin-meta");
        let err = delete_error_event(mp4.to_string_lossy().to_string(), "cualquiera".to_string())
            .await
            .expect_err("sin .json no se puede borrar nada");
        assert!(err.contains("No metadata found"), "mensaje inesperado: {err}");
    }

    #[tokio::test]
    async fn borrar_un_id_que_no_esta_es_error() {
        let mp4 = temp_clip("del-id-raro");
        add_one(&mp4).await;
        let err = delete_error_event(mp4.to_string_lossy().to_string(), "otro-id".to_string())
            .await
            .expect_err("un id inexistente no puede reportar éxito");
        assert!(err.contains("no longer exists"), "mensaje inesperado: {err}");
    }

    #[tokio::test]
    async fn borrar_de_verdad_quita_el_evento() {
        let mp4 = temp_clip("del-ok");
        let id = add_one(&mp4).await;
        delete_error_event(mp4.to_string_lossy().to_string(), id).await.unwrap();
        assert!(load_clip_meta(&mp4).await.unwrap().events.is_empty());
    }

    #[tokio::test]
    async fn editar_un_id_que_no_esta_no_toca_el_fichero() {
        let mp4 = temp_clip("edit-id-raro");
        add_one(&mp4).await;
        let err = edit_error_event(
            mp4.to_string_lossy().to_string(),
            "otro-id".to_string(),
            "texto nuevo".to_string(),
            "macro".to_string(),
            None,
        )
        .await
        .expect_err("editar un id inexistente no puede reportar éxito");
        assert!(err.contains("no longer exists"), "mensaje inesperado: {err}");

        // El evento original debe seguir intacto: antes se reescribía el fichero igualmente.
        let meta = load_clip_meta(&mp4).await.unwrap();
        assert_eq!(meta.events[0].text, "ward mal puesto");
    }

    #[tokio::test]
    async fn la_nota_se_guarda_aunque_no_hubiera_metadata() {
        let mp4 = temp_clip("nota");
        update_error_note(mp4.to_string_lossy().to_string(), "revisar esto".to_string())
            .await
            .unwrap();
        assert_eq!(load_clip_meta(&mp4).await.unwrap().note, "revisar esto");
    }
}
