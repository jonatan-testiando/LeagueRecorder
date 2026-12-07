use super::*;

/// Aviso de la grabadora hacia la interfaz. Se emite como evento `recorder_alert`.
///
/// Existe porque hasta ahora TODOS los fallos de grabación morían en un
/// `eprintln!`: la partida se quedaba sin vídeo y la app no lo decía en ningún
/// sitio. `kind` es la clave estable (el texto lo traduce el frontend);
/// `message` es un respaldo legible y `detail` el motivo técnico o la ruta.
#[derive(serde::Serialize, Clone)]
pub struct RecorderAlert {
    /// "start_failed" | "stopped_unexpectedly" | "disk_low" | "disk_full"
    /// | "replay_saved" | "replay_failed"
    pub kind: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Emite un `recorder_alert`. Best-effort: si la ventana no está, no pasa nada.
pub fn emit_recorder_alert(
    app: &tauri::AppHandle,
    kind: &str,
    message: &str,
    detail: Option<String>,
) {
    let _ = app.emit(
        "recorder_alert",
        RecorderAlert {
            kind: kind.to_string(),
            message: message.to_string(),
            detail,
        },
    );
}

/// Esperas entre intentos de sincronizar tras la partida, en segundos. Con el
/// id exacto el primero sale en cuanto el cliente da la partida por acabada, y
/// pedirla antes de que Riot la publique solo cuesta un 404. Sin él se espera
/// al minuto: el emparejado por duración, con la nueva aún sin publicar,
/// podría quedarse con la anterior.
const ESPERAS_CON_ID: [u64; 5] = [0, 30, 60, 120, 300];
const ESPERAS_SIN_ID: [u64; 3] = [60, 120, 300];
/// Lo más que se espera a que el cliente cierre la partida. Quien se queda en
/// la pantalla de victoria no frena la sincronización: Riot publica igual.
const MAX_ESPERA_LCU: Duration = Duration::from_secs(90);

/// Sincroniza con Riot la partida recién guardada, reintentando mientras Riot
/// no la haya publicado.
///
/// El disparo es la transición de gameflow del cliente (`lcu.rs`): de partida
/// a estadísticas, honor o sala. La espera fija de 60 s queda para cuando no
/// hay `gameId` o no hay cliente al que preguntar.
pub async fn sincronizar_tras_partida(
    match_id: &str,
    jugador: &str,
    id_exacto: bool,
) -> Result<MatchMetadata, String> {
    if !crate::riot_api::hay_credencial() {
        return Err(crate::riot_api::SYNC_SIN_CLAVE.to_string());
    }
    let esperas: &[u64] = if id_exacto {
        if crate::lcu::esperar_fin_de_partida(MAX_ESPERA_LCU).await {
            println!("LCU: la partida {match_id} ha terminado para el cliente; se sincroniza ya.");
        }
        &ESPERAS_CON_ID
    } else {
        &ESPERAS_SIN_ID
    };
    let mut intento = 0;
    loop {
        let espera = esperas[intento];
        if espera > 0 {
            println!("Esperando {espera} s antes de sincronizar con Riot API la partida {match_id}...");
            tokio::time::sleep(Duration::from_secs(espera)).await;
        }
        let r = crate::riot_api::sync_riot_data(match_id, jugador).await;
        match &r {
            Err(e) if e.starts_with(crate::riot_api::SYNC_PENDIENTE) && intento + 1 < esperas.len() => {
                println!("{e}; se reintenta.");
                intento += 1;
            }
            _ => return r,
        }
    }
}

/// Progreso del mantenimiento de la biblioteca al arrancar. Se emite como
/// evento `library_maintenance`.
///
/// `phase` es la clave estable de la etapa: `"migration"`, `"camera"`,
/// `"impact"` o `"done"`. `done`/`total` son partidas (0/0 en las etapas que no
/// cuentan partidas). La UI puede ignorarlo por completo: el mantenimiento
/// corre igual y en segundo plano.
#[derive(serde::Serialize, Clone)]
pub struct MaintenanceProgress {
    pub phase: String,
    pub done: usize,
    pub total: usize,
}

/// Emite un `library_maintenance`. Best-effort, como el resto de eventos: si la
/// ventana aún no está montada no pasa nada.
pub fn emit_maintenance(app: &tauri::AppHandle, phase: &str, done: usize, total: usize) {
    let _ = app.emit(
        "library_maintenance",
        MaintenanceProgress { phase: phase.to_string(), done, total },
    );
}
