use super::*;

#[derive(serde::Serialize)]
pub struct DiskSpaceInfo {
    pub used_bytes: u64,
    pub total_bytes: u64,
    /// Bytes libres REALES del volumen donde se graba. 0 si no se pudo consultar.
    /// La cuota de la app no dice nada de esto: se puede estar al 20% de la cuota
    /// y no caber una partida más porque el disco está lleno por otras cosas.
    pub free_bytes: u64,
    /// Capacidad total de ese volumen. 0 si no se pudo consultar.
    pub drive_total_bytes: u64,
}

#[tauri::command]
pub async fn get_disk_usage() -> DiskSpaceInfo {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_disk_usage");
    // El total es la CUOTA CONFIGURADA, no un 100 fijo: la barra, el aviso de
    // "disco ajustado" (>=85%) y la limpieza rápida de la biblioteca calculan
    // el porcentaje contra este número, y con el límite inventado mentían.
    let quota_gb = crate::storage::load_config()
        .max_storage_gb
        .max(crate::storage::MIN_STORAGE_GB);
    let (free_bytes, drive_total_bytes) =
        crate::storage::disk_space_bytes(&crate::storage::get_videos_dir()).unwrap_or((0, 0));
    DiskSpaceInfo {
        // Cacheado (60 s): recorrer el árbol entero en cada refresco de la
        // biblioteca era una lectura de disco periódica para pintar una barra.
        used_bytes: crate::storage::videos_dir_size_cached(),
        total_bytes: quota_gb * 1024 * 1024 * 1024,
        free_bytes,
        drive_total_bytes,
    }
}

/// Cuántos vídeos borraría el borrado automático con estos límites. Solo mira:
/// Ajustes lo pregunta antes de guardar una cuota o una antigüedad más bajas.
#[tauri::command]
pub async fn preview_storage_limits(
    max_storage_gb: u64,
    auto_prune_days: u32,
) -> crate::storage::BorradoPrevisto {
    let _medida = crate::medida::Tramo::nuevo("cmd/preview_storage_limits");
    crate::storage::borrado_previsto(max_storage_gb, auto_prune_days)
}

/// Atajos globales configurables. Fichero propio, ver `storage::HotkeyConfig`.
#[tauri::command]
pub fn get_hotkeys() -> crate::storage::HotkeyConfig {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_hotkeys");
    crate::storage::load_hotkeys()
}

#[tauri::command]
pub fn set_hotkeys(
    replay: String,
    ult_state: State<'_, Arc<UltState>>,
) -> Result<crate::storage::HotkeyConfig, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/set_hotkeys");
    let escrito = replay.trim().to_uppercase();
    // Una tecla que el listener no sabe parsear dejaría el atajo muerto sin decir
    // nada: se rechaza aquí, que es donde el usuario puede corregirlo.
    let Some(tecla) = crate::training::parse_key(&escrito) else {
        return Err(format!("Unrecognized key: \"{escrito}\""));
    };
    // Se guarda el nombre CANÓNICO, no el que se escribió: "kp3", "numpad3" y
    // "NUM3" son la misma tecla, y dejar en el fichero la forma que tecleó cada
    // uno obliga a que todo lo que lo lea vuelva a normalizar.
    let replay = crate::training::key_name(tecla).unwrap_or(escrito);
    let cfg = crate::storage::HotkeyConfig { replay };
    crate::storage::save_hotkeys(&cfg)?;
    // El listener global lee de aquí en cada pulsación: sin esto el cambio no
    // valdría hasta reiniciar la app.
    *ult_state.replay_key.lock().unwrap() = cfg.replay.clone();
    Ok(cfg)
}

#[tauri::command]
pub fn get_app_config() -> crate::storage::AppConfig {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_app_config");
    crate::storage::load_config()
}

/// Parche de configuración: solo lo que venga puesto se toca.
///
/// Antes esto eran siete argumentos posicionales, y quien llamaba tenía que
/// mandar la config ENTERA aunque solo quisiera cambiar el idioma. El selector
/// de idioma omitía `minimap_scale`, así que cambiar de idioma reseteaba la
/// calibración del minimapa a 1 y lanzaba un recálculo de todas las partidas en
/// segundo plano, sin decir nada.
#[derive(serde::Deserialize, Default)]
#[serde(default)]
pub struct AppConfigPatch {
    pub save_directory: Option<String>,
    pub riot_api_key: Option<String>,
    pub auto_dataset_generator: Option<bool>,
    pub max_storage_gb: Option<u64>,
    pub auto_prune_days: Option<u32>,
    pub language: Option<String>,
    pub theme: Option<String>,
    /// 0 = automático; si no, el factor de zoom de la interfaz.
    pub ui_scale: Option<f64>,
    /// Ausente = no se toca; `null` = automático (lo detectado); un número =
    /// `MinimapScale` forzado. Por eso es un `Option` doble.
    #[serde(deserialize_with = "presente")]
    pub minimap_scale_override: Option<Option<f64>>,
    pub riot_platform: Option<String>,
    pub riot_proxy_url: Option<String>,
    pub onboarding_done: Option<bool>,
    pub backup_mirror_dir: Option<String>,
    pub analyze_after_game: Option<bool>,
}

/// Distingue un campo AUSENTE (el `default`, `None`) de uno puesto a `null`
/// (`Some(None)`): serde por sí solo los confunde en un `Option<Option<_>>`.
fn presente<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    serde::Deserialize::deserialize(d).map(Some)
}

#[tauri::command]
pub fn set_app_config(app: tauri::AppHandle, patch: AppConfigPatch) -> Result<(), String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/set_app_config");
    let mut config = crate::storage::load_config();
    if let Some(d) = patch.save_directory {
        config.save_directory = d;
    }
    // Se recorta: pegar la clave desde una web o una captura arrastra espacios y
    // tabuladores invisibles. HTTP los tolera en la cabecera por accidente, así
    // que el fallo no sale por ningún lado hasta que algo se comporta raro.
    if let Some(k) = patch.riot_api_key {
        config.riot_api_key = k.trim().to_string();
    }
    if let Some(v) = patch.auto_dataset_generator {
        config.auto_dataset_generator = v;
    }
    // Ambos valores mandan sobre un borrado automático de ficheros, así que se
    // acotan aquí y no solo en la UI: una cuota de 0 GB vaciaría la biblioteca.
    if let Some(gb) = patch.max_storage_gb {
        config.max_storage_gb = gb.clamp(crate::storage::MIN_STORAGE_GB, 100_000);
    }
    if let Some(d) = patch.auto_prune_days {
        config.auto_prune_days = d.min(3650);
    }
    // Cualquier valor desconocido cae a ingles: mejor eso que una UI a medio
    // traducir si algun dia llega un idioma que no existe.
    if let Some(l) = patch.language {
        config.language = if l == "es" { "es".to_string() } else { "en".to_string() };
    }
    // Tema: solo los tres valores conocidos; cualquier otro cae al oscuro.
    if let Some(t) = patch.theme {
        config.theme = match t.as_str() {
            "light" | "system" => t,
            _ => "dark".to_string(),
        };
    }
    // Tamaño de la interfaz: se acota aquí y se aplica en cuanto se guarda.
    let escala_nueva = patch
        .ui_scale
        .map(crate::escala::sanear)
        .filter(|v| *v != config.ui_scale);
    if let Some(v) = escala_nueva {
        config.ui_scale = v;
    }
    // Plataforma de Riot: "auto" o una de las conocidas. Al fijarla a mano se
    // olvida la sondeada, que puede ser de otra cuenta.
    if let Some(p) = patch.riot_platform {
        let nueva = crate::riot_api::platform_conocida(&p)
            .unwrap_or_else(|| "auto".to_string());
        if nueva != config.riot_platform {
            config.riot_platform = nueva;
            config.riot_platform_detected.clear();
        }
    }
    if let Some(u) = patch.riot_proxy_url {
        config.riot_proxy_url = u.trim().trim_end_matches('/').to_string();
    }
    if let Some(v) = patch.onboarding_done {
        config.onboarding_done = v;
    }
    if let Some(v) = patch.analyze_after_game {
        config.analyze_after_game = v;
    }
    // Espejo de copia. Se acepta cualquier ruta (aún puede no existir: OneDrive
    // crea la carpeta al iniciar sesión) y el error de escritura se registra al
    // guardar, no aquí — ver `storage::mirror_match`.
    if let Some(d) = patch.backup_mirror_dir {
        config.backup_mirror_dir = d.trim().to_string();
    }
    // La misma cota que aplica la geometría (`camera_input::minimapa_rect`): el
    // deslizador de League va de 0 a 3. Un número roto se lee como "automático".
    if let Some(s) = patch.minimap_scale_override {
        let nueva = s
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0.0, crate::camera_input::ESCALA_MAX));
        // Al cambiar de verdad, las miradas ya calculadas se recalculan en
        // segundo plano: sin esto la calibración solo valía hacia delante.
        if nueva != config.minimap_scale_override {
            config.minimap_scale_override = nueva;
            crate::camera_input::spawn_regenerate_all(crate::camera_input::Calibracion::de_config(&config));
        }
    }
    // El fallo al escribir sube hasta la UI: guardar en silencio y mentir era
    // peor que no guardar.
    crate::storage::save_config(&config)?;
    if escala_nueva.is_some() {
        crate::escala::aplicar(&app, false);
    }
    Ok(())
}

#[cfg(test)]
mod patch_tests {
    use super::AppConfigPatch;

    /// El campo ausente no toca nada; `null` vuelve a automático; un número
    /// fuerza la escala. Si los dos primeros se confundieran, cambiar el idioma
    /// (que manda un parche sin este campo) borraría la escala forzada.
    #[test]
    fn la_escala_forzada_distingue_ausente_de_null() {
        let p = |txt: &str| serde_json::from_str::<AppConfigPatch>(txt).unwrap().minimap_scale_override;
        assert_eq!(p(r#"{"language":"es"}"#), None);
        assert_eq!(p(r#"{"minimap_scale_override":null}"#), Some(None));
        assert_eq!(p(r#"{"minimap_scale_override":2.5}"#), Some(Some(2.5)));
    }
}
