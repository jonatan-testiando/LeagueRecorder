use super::*;

#[tauri::command]
pub async fn get_recorded_matches() -> Vec<MatchMetadata> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_recorded_matches");
    tauri::async_runtime::spawn_blocking(|| load_all_matches().into_iter().map(para_la_lista).collect())
        .await
        .unwrap_or_default()
}

/// Una partida tal como va en la lista del frontend.
///
/// Sin la estela (ya no se serializa) y sin dos series que ninguna pantalla lee
/// de la lista: `apm_series` (nadie la usa en el frontend) y `item_purchases`
/// (solo el reproductor, que pide el detalle). Eran el 19 % de lo que cruzaba.
fn para_la_lista(mut m: MatchMetadata) -> MatchMetadata {
    m.apm_series = Vec::new();
    m.item_purchases = Vec::new();
    m
}

/// Una partida de la lista con su versión (ver `storage::listado_con_versiones`).
#[derive(serde::Serialize)]
pub struct EntradaLista {
    pub v: String,
    pub m: MatchMetadata,
}

/// La lista contada como cambios: el orden completo (solo ids) y las partidas
/// nuevas o cambiadas. Las que ya no están en `orden` se han borrado.
#[derive(serde::Serialize)]
pub struct CambiosLista {
    pub orden: Vec<String>,
    pub cambiadas: Vec<EntradaLista>,
}

/// La lista de partidas, solo lo que ha cambiado desde lo que tiene el frontend.
///
/// `conocidas` es id → versión de lo que ya tiene. La lista se pide al
/// arrancar, cada 5 minutos, cada 15 s durante el post-partida y tras cada
/// sincronización; mandarla entera cada vez eran 6 MB de JSON con 300 partidas
/// y 20 MB con 1.000 (~120 y ~380 ms de ida y vuelta medidos en el WebView)
/// para, casi siempre, no traer nada nuevo.
///
/// Si la carpeta no se puede abrir (un disco externo sin conectar) o la lectura
/// revienta, es un error y no una lista vacía: con la vacía, la interfaz daba
/// todas las partidas por borradas.
#[tauri::command]
pub async fn get_recorded_matches_delta(conocidas: std::collections::HashMap<String, String>) -> Result<CambiosLista, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_recorded_matches_delta");
    let r = tauri::async_runtime::spawn_blocking(move || {
        let dir = crate::storage::get_videos_dir();
        std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let lista = crate::storage::recorrer(|id, v| v.is_empty() || conocidas.get(id).map(String::as_str) != Some(v));
        let mut orden = Vec::with_capacity(lista.len());
        let mut cambiadas = Vec::new();
        for (id, v, m) in lista {
            if let Some(m) = m {
                cambiadas.push(EntradaLista { v, m: para_la_lista(m) });
            }
            orden.push(id);
        }
        Ok(CambiosLista { orden, cambiadas })
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    PRIMERA_LISTA.store(true, Ordering::Relaxed);
    r
}

/// La interfaz ya tiene su primera lista de partidas (la de Hoy).
static PRIMERA_LISTA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Espera a que la interfaz tenga su primera lista, o `max`. Para lo que relee
/// la biblioteca al arrancar y no corre prisa: con la caché de disco fría
/// (el primer arranque del día) le quitaba disco a lo que pinta Hoy.
pub async fn esperar_primera_lista(max: std::time::Duration) {
    let fin = std::time::Instant::now() + max;
    while !PRIMERA_LISTA.load(Ordering::Relaxed) && std::time::Instant::now() < fin {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

pub fn delete_match_bloqueante(id: String) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("bloqueante/delete_match");
    // El registro de entrenamiento vive fuera de la carpeta de la partida: hay que
    // borrarlo aparte para no dejar huérfanos en %APPDATA%.
    awareness::delete_record(&id);
    let r = delete_match_files(&id);
    crate::storage::invalidate_disk_cache();
    r
}

/// Comando de [`delete_match_bloqueante`] fuera del hilo principal: en Tauri 2 un
/// comando síncrono corre en el hilo de la ventana y la congela mientras
/// toca disco.
#[tauri::command]
pub async fn delete_match(id: String) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/delete_match");
    tauri::async_runtime::spawn_blocking(move || delete_match_bloqueante(id)).await.map_err(|e| e.to_string())?
}

/// Borrado por lotes en UNA llamada: en serie (dos borrados en paralelo pueden
/// pisarse al mudar clips a `recortes/`) y con un solo refresco de la caché de
/// disco al final. Devuelve los ids que no se pudieron borrar.
pub fn delete_matches_bloqueante(ids: Vec<String>) -> Vec<String> {
    let _medida = crate::medida::Tramo::nuevo("bloqueante/delete_matches");
    let mut fallidos = Vec::new();
    for id in &ids {
        awareness::delete_record(id);
        if delete_match_files(id).is_err() {
            fallidos.push(id.clone());
        }
    }
    crate::storage::invalidate_disk_cache();
    fallidos
}

/// Comando de [`delete_matches_bloqueante`] fuera del hilo principal: en Tauri 2 un
/// comando síncrono corre en el hilo de la ventana y la congela mientras
/// toca disco.
#[tauri::command]
pub async fn delete_matches(ids: Vec<String>) -> Vec<String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/delete_matches");
    tauri::async_runtime::spawn_blocking(move || delete_matches_bloqueante(ids)).await.unwrap_or_default()
}

/// Borra solo el vídeo de estas partidas; sus datos se quedan. Devuelve los ids
/// que no se pudieron.
#[tauri::command]
pub async fn delete_match_videos(ids: Vec<String>) -> Vec<String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/delete_match_videos");
    let copia = ids.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let fallidos = ids
            .into_iter()
            .filter(|id| match crate::storage::liberar_video(id) {
                Ok(_) => false,
                Err(e) => {
                    eprintln!("No se pudo borrar el vídeo de {id}: {e}");
                    true
                }
            })
            .collect();
        crate::storage::invalidate_disk_cache();
        fallidos
    })
    .await
    .unwrap_or(copia)
}

/// Persiste los comentarios (con marca de tiempo) de una partida en su JSON.
pub fn save_match_comments_bloqueante(
    match_id: String,
    comments: Vec<crate::storage::Comment>,
) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("bloqueante/save_match_comments");
    crate::storage::save_comments(&match_id, comments)
}

/// Comando de [`save_match_comments_bloqueante`] fuera del hilo principal: en Tauri 2 un
/// comando síncrono corre en el hilo de la ventana y la congela mientras
/// toca disco.
#[tauri::command]
pub async fn save_match_comments(match_id: String, comments: Vec<crate::storage::Comment>) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/save_match_comments");
    tauri::async_runtime::spawn_blocking(move || save_match_comments_bloqueante(match_id, comments)).await.map_err(|e| e.to_string())?
}

/// Marca o desmarca un suceso como revisado, para la cola de revisión.
///
/// Se guarda en el propio JSON de la partida, junto a los comentarios: revisar
/// una partida es una tarea con estado, y ese estado tiene que sobrevivir a
/// cerrar la app.
pub fn set_event_reviewed_bloqueante(match_id: String, time: f64, reviewed: bool) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("bloqueante/set_event_reviewed");
    crate::storage::set_event_reviewed(&match_id, time, reviewed)
}

/// Comando de [`set_event_reviewed_bloqueante`] fuera del hilo principal: en Tauri 2 un
/// comando síncrono corre en el hilo de la ventana y la congela mientras
/// toca disco.
#[tauri::command]
pub async fn set_event_reviewed(match_id: String, time: f64, reviewed: bool) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/set_event_reviewed");
    tauri::async_runtime::spawn_blocking(move || set_event_reviewed_bloqueante(match_id, time, reviewed)).await.map_err(|e| e.to_string())?
}

/// Rellena el scoreboard (10 jugadores) de una partida ya sincronizada con Riot. Devuelve la
/// metadata actualizada. Para partidas antiguas sin `participants`.
#[tauri::command]
pub async fn sync_match_now(match_id: String) -> Result<crate::storage::MatchMetadata, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/sync_match_now");
    crate::riot_api::backfill_participants(&match_id).await
}

/// Comprueba la clave de Riot que está guardada ahora mismo. La UI lo llama al
/// guardarla: sin esto, una clave mala no se nota hasta que algo falla mucho
/// después y con un error que no la señala.
///
/// Recibe el `AppHandle` para dejarlo registrado: es la vía por la que el resto
/// del módulo de Riot puede emitir `riot_key_status` desde funciones que no lo
/// reciben. La UI llama a esto al arrancar, así que el banner de la clave está
/// bien desde el primer segundo.
#[tauri::command]
pub async fn check_riot_key(app: tauri::AppHandle) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/check_riot_key");
    crate::riot_api::set_app_handle(app);
    let config = crate::storage::load_config();
    // Con proxy la clave la pone el servidor: no hay nada que comprobar aquí.
    let hay_proxy = !config.riot_proxy_url.trim().is_empty();
    if config.riot_api_key.trim().is_empty() && !hay_proxy {
        crate::riot_api::emit_key_status("missing", "No hay clave de Riot configurada");
        return Err("No hay clave configurada".to_string());
    }
    let r = crate::riot_api::RiotApiClient::with_config(config.riot_api_key.clone(), &config)
        .check_key()
        .await;
    if r.is_ok() {
        crate::riot_api::emit_key_status("ok", "");
    }
    r
}
