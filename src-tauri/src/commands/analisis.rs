/// Reparto de crédito de los 10 jugadores: cuánto oro de asesinatos les adjudica
/// el marcador por rematar, cuánto les corresponde por el daño que pusieron de
/// verdad, y lo que costó cada muerte. Ver `crate::attribution`.
#[tauri::command]
pub async fn get_match_attribution(
    match_id: String,
) -> Result<Vec<crate::attribution::PlayerCredit>, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_match_attribution");
    crate::riot_api::attribution_for(&match_id).await
}

/// Procesa el vídeo de una partida para sacar posiciones densas del minimapa.
///
/// Devuelve enseguida: el trabajo (unos 2 min) va en un hilo aparte y avisa por
/// el evento `minimap_progress` con `(match_id, porcentaje)`. El −1 significa
/// que terminó mal.
///
/// **Lo pide el usuario, no la navegación.** Esto se llamaba solo al abrir la
/// pestaña de Impacto y, como el hijo salía con consola propia, cerrar esa
/// ventana negra mataba el trabajo antes de que escribiera nada.
#[tauri::command]
pub async fn process_match_minimap(app: tauri::AppHandle, match_id: String) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/process_match_minimap");
    crate::minimap::spawn_processing(&app, &match_id)
}

/// En qué punto está ese procesado, y cuánto hay hecho de una pasada anterior.
#[derive(serde::Serialize)]
pub struct MinimapStatus {
    pub state: crate::minimap::Estado,
    /// 0-100 de lo ya guardado, si quedó trabajo a medias.
    pub saved_progress: Option<f64>,
}

#[tauri::command]
pub async fn get_minimap_status(
    app: tauri::AppHandle,
    match_id: String,
) -> Result<MinimapStatus, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_minimap_status");
    Ok(MinimapStatus {
        state: crate::minimap::estado(&app, &match_id),
        saved_progress: crate::minimap::avance_guardado(&match_id),
    })
}

/// Para el procesado a medias. Lo calculado hasta ahora se conserva y la
/// siguiente pasada lo retoma donde lo dejó.
/// Cuántas partidas faltan por medir con el vídeo y, si hay un lote en marcha,
/// por dónde va. Ver `crate::minimap::Lote`.
#[derive(serde::Serialize)]
pub struct MinimapBatchStatus {
    pub pending: usize,
    /// Medidas con el detector anterior (sin el recuadro de la cámara) o con
    /// otro recorte del minimapa: el lote también las vuelve a medir.
    pub outdated: usize,
    /// De esas, las que sólo están mal por el recorte (los ajustes del juego,
    /// o la escala forzada en Ajustes, lo ponen en otro sitio).
    pub other_crop: usize,
    /// Con el minimapa al día pero sin el HUD (vida y efectos, para "Golpes
    /// que te comes") o sin las oleadas leídas: el lote también las lee.
    pub hud_pending: usize,
    pub batch: Option<crate::minimap::Lote>,
}

#[tauri::command]
pub async fn get_minimap_batch(app: tauri::AppHandle) -> Result<MinimapBatchStatus, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_minimap_batch");
    let desactualizadas = crate::minimap::desactualizadas(&app);
    Ok(MinimapBatchStatus {
        pending: crate::minimap::pendientes(&app).len(),
        outdated: desactualizadas.len(),
        other_crop: desactualizadas.iter().filter(|id| crate::minimap::con_camara(id)).count(),
        hud_pending: {
            let mut ids = crate::hud::pendientes(&app);
            for id in crate::oleadas::pendientes(&app).into_iter().chain(crate::barras::pendientes(&app)) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            ids.len()
        },
        batch: crate::minimap::estado_lote(),
    })
}

/// Procesa, una detrás de otra, todas las partidas que aún no tienen el minimapa
/// medido. Vuelve enseguida; el avance llega por el evento `minimap_batch` (y el
/// de cada partida por `minimap_progress`, como siempre).
#[tauri::command]
pub async fn process_missing_minimaps(app: tauri::AppHandle) -> Result<crate::minimap::Lote, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/process_missing_minimaps");
    crate::minimap::lanzar_lote(&app)
}

#[tauri::command]
pub async fn cancel_missing_minimaps() -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/cancel_missing_minimaps");
    crate::minimap::parar_lote();
    Ok(())
}

#[tauri::command]
pub async fn cancel_match_minimap(match_id: String) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/cancel_match_minimap");
    crate::minimap::cancelar(&match_id);
    Ok(())
}

/// Tramos en los que un jugador tuvo más rivales encima que aliados, con lo que
/// su equipo consiguió lejos de allí mientras tanto. Ver `crate::pressure`.
/// Tiempos en el eje del vídeo.
#[tauri::command]
pub async fn get_match_pressure(
    match_id: String,
) -> Result<Vec<crate::pressure::PressureWindow>, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_match_pressure");
    crate::riot_api::pressure_for(&match_id).await
}
