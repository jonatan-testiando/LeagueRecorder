//! Partidas a medias: lo que se sabe de la que se está jugando, a salvo en disco.
//!
//! Hasta la 1.2.49 los sucesos, la estela del ratón, el oro y el APM vivían en
//! memoria hasta `finalize_match`. Si la app moría antes (un cuelgue, «Salir» en
//! la bandeja, un corte de luz), quedaba un mp4 sin `{id}.json`: un vídeo de
//! gigas que la biblioteca no ve.
//!
//! Ahora el monitor de partida guarda su estado cada [`GUARDAR_CADA`] en
//! `%APPDATA%/LeagueRecorder/en_curso/<id>/`, y al arrancar [`recuperar`] monta
//! la partida con eso y con su vídeo. Va fuera de la biblioteca a propósito: la
//! fecha de las carpetas de partida es la firma de los resúmenes (`indice.rs`) y
//! escribir en una cada medio minuto los invalidaría durante toda la partida.
//!
//! La carpeta pasa por dos estados:
//!   - con `estado.json`: la partida no se llegó a guardar;
//!   - solo con `sincronizar`: está guardada, pero la app se cerró antes de
//!     traer sus datos de Riot. Se piden en el siguiente arranque.

use crate::awareness::AwarenessRecord;
use crate::storage::{MatchEvent, MatchMetadata, MouseEventData};
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Cada cuánto se guarda la partida en curso. Son 1-2 MB de escritura y unos
/// milisegundos del hilo del monitor: lo que se pierde en una caída es, como
/// mucho, este rato de sucesos y estela (el vídeo no).
pub const GUARDAR_CADA: Duration = Duration::from_secs(30);

const ESTADO: &str = "estado.json";
const ENTRENAMIENTO: &str = "entrenamiento.json";
const SINCRONIZAR: &str = "sincronizar";

/// Lo más que se espera a que se suelte el vídeo: si la app acaba de morir, su
/// servidor de grabación aún lo está cerrando.
const ESPERA_VIDEO: Duration = Duration::from_secs(45);
/// Sin vídeo y con menos datos que esto no hay partida que enseñar.
const MIN_SIN_VIDEO: f64 = 60.0;
/// Días que se sigue intentando traer de Riot una partida pendiente.
const DIAS_PENDIENTE: u64 = 3;

/// Todo lo recogido de una partida salvo la estela, que va en su formato.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Estado {
    pub id: String,
    /// Grabación de prueba desde Ajustes: sin partida detrás.
    pub manual: bool,
    pub champion: String,
    pub active_player: String,
    /// Cuándo empezó, en el formato de `MatchMetadata::date`.
    pub fecha: String,
    /// Segundos desde que empezó hasta este guardado.
    pub segundos: f64,
    pub events: Vec<MatchEvent>,
    /// (tiempo de partida, acciones acumuladas).
    pub apm_samples: Vec<(f64, u64)>,
    /// (tiempo de partida, oro).
    pub gold_samples: Vec<(f64, f64)>,
    /// Teclas de cámara aliada, en tiempo de partida.
    pub teclas_camara: Vec<f64>,
    /// `t_partida - t_vídeo`.
    pub game_time_offset: Option<f64>,
    /// Segundos esperando a un juego caído. Ver `ActiveMatchState::sin_juego`.
    pub sin_juego: f64,
    pub mouse_space: (u32, u32),
    pub hud_settings: Option<crate::ajustes_juego::HudSettings>,
    pub game_id: Option<i64>,
    pub queue_id: Option<i32>,
    pub platform_id: Option<String>,
}

impl Estado {
    /// ¿Contó la API del juego el final de la partida?
    pub fn tiene_final(&self) -> bool {
        self.events.iter().any(|e| e.r#type == "GameEnd")
    }

    /// Los metadatos de la partida. Los montan igual el final normal y la
    /// recuperación.
    ///
    /// `grabado` son los segundos que duró y `duracion` los que quedan en el
    /// vídeo, que pueden ser menos (las salidas bruscas se recortan).
    pub fn metadata(&self, estela: Vec<MouseEventData>, grabado: f64, duracion: f64, video_path: String) -> MatchMetadata {
        // Segundos de vídeo que preceden al 0:00 del reloj de la partida (la carga).
        // `game_time_offset` es `t_partida - t_vídeo`, así que el desfase inverso
        // —el que convierte tiempo de partida en tiempo de vídeo— es su negativo.
        let video_offset = self.game_time_offset.map(|o| 0.0 - o);
        let a_video = |t: f64| (t + video_offset.unwrap_or(0.0)).max(0.0);

        // Las muestras de APM y las teclas de cámara se recogen en tiempo de
        // partida, pero se pintan sobre la línea del vídeo.
        let muestras: Vec<(f64, u64)> = self.apm_samples.iter().map(|(t, a)| (a_video(*t), *a)).collect();
        let (apm, apm_series) = crate::commands::compute_apm(&muestras, grabado, self.sin_juego);

        let mut events = self.events.clone();
        if !self.tiene_final() {
            // subtype "recording": marca que este GameEnd es el de respaldo, el que
            // se inventa cuando no llega el de la API. La alineación necesita
            // distinguirlo, y antes lo hacía comparando la frase, que es frágil.
            events.push(MatchEvent::plain("GameEnd", Some("recording"), grabado, "Recording finished".to_string()));
        }
        // El último GameEnd con resultado manda (subtype win/lose de la API).
        let result = events
            .iter()
            .filter(|e| e.r#type == "GameEnd")
            .filter_map(|e| match e.subtype.as_deref() {
                Some("win") => Some("Victory"),
                Some("lose") => Some("Defeat"),
                _ => None,
            })
            .next_back()
            .unwrap_or("Unknown");

        MatchMetadata {
            id: self.id.clone(),
            game_duration: duracion,
            video_path,
            result: result.to_string(),
            champion: self.champion.clone(),
            date: self.fecha.clone(),
            events,
            apm,
            apm_series,
            mouse_events: estela,
            mouse_space_w: self.mouse_space.0,
            mouse_space_h: self.mouse_space.1,
            hud_settings: self.hud_settings.clone(),
            // La de Riot la sobrescribe al sincronizar con el mismo número; hasta
            // entonces la biblioteca ya sabe de qué cola es.
            queue: self.queue_id,
            camera_snaps: self.teclas_camara.iter().map(|t| a_video(*t)).collect(),
            video_offset,
            game_id: self.game_id,
            platform_id: self.platform_id.clone(),
            ..Default::default()
        }
    }
}

/// Guarda una partida terminada en la biblioteca, con sus miradas y su oro.
pub fn guardar_partida(m: &mut MatchMetadata, e: &Estado) -> Result<(), String> {
    if !e.manual {
        // Las miradas al mapa: las teclas de cámara MÁS los clics de minimapa de la
        // estela. Con esto una grabación local no necesita el detector por vídeo.
        // Ver `camera_input`.
        let miradas = crate::camera_input::looks_from_input(
            m,
            &m.camera_snaps,
            crate::camera_input::Calibracion::actual().rect(m),
        );
        crate::camera_input::write_report(m, &miradas);
        m.camera_snaps = miradas.iter().map(|l| l.t).collect();
    }
    let dir = crate::storage::get_match_dir(&m.id);
    // El oro va en su propio fichero: la metadata se lee entera al listar la
    // biblioteca y no necesita 2.000 muestras por partida.
    crate::gold::write(&dir, &e.gold_samples);
    crate::storage::save_match_metadata(m)?;
    // Al disco de verdad antes de que nadie tire la copia de `en_curso`.
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(dir.join(format!("{}.json", m.id))) {
        let _ = f.sync_all();
    }
    Ok(())
}

// --- En disco ----------------------------------------------------------------

/// Carpeta de las partidas sin guardar (o guardadas y sin sincronizar).
fn base() -> PathBuf {
    crate::storage::get_config_path().with_file_name("en_curso")
}

fn carpeta(id: &str) -> PathBuf {
    base().join(id)
}

/// Como `storage::escribir_atomico`, pero con los datos en el disco antes de
/// renombrar: sin eso, un corte de luz deja el nombre nuevo con ceros dentro.
fn escribir(ruta: &Path, datos: &[u8]) -> std::io::Result<()> {
    let tmp = ruta.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(datos)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, ruta)
}

fn escribir_estado(
    dir: &Path,
    e: &Estado,
    estela: &[MouseEventData],
    entrenamiento: Option<&AwarenessRecord>,
) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    if !estela.is_empty() {
        escribir(&crate::estela::ruta(dir), &crate::estela::codificar(estela))?;
    }
    if let Some(a) = entrenamiento {
        escribir(&dir.join(ENTRENAMIENTO), &serde_json::to_vec(a)?)?;
    }
    escribir(&dir.join(ESTADO), &serde_json::to_vec(e)?)
}

/// Guarda la partida en curso. Los fallos (disco lleno) se cuentan y ya: la
/// partida sigue, que es lo importante.
pub fn guardar(e: &Estado, estela: &[MouseEventData], entrenamiento: Option<&AwarenessRecord>) {
    let _medida = crate::medida::Tramo::nuevo("recuperacion/guardar");
    if let Err(err) = escribir_estado(&carpeta(&e.id), e, estela, entrenamiento) {
        eprintln!("No se pudo guardar la partida en curso: {err}");
    }
}

/// La partida ya está en la biblioteca: solo queda pendiente traerla de Riot.
pub fn guardada(id: &str, jugador: &str) {
    let dir = carpeta(id);
    if !dir.exists() {
        return;
    }
    // Primero la marca nueva y luego fuera lo viejo: si se corta en medio, el
    // arranque ve la partida en la biblioteca y no la vuelve a montar.
    let _ = escribir(&dir.join(SINCRONIZAR), jugador.as_bytes());
    for f in [ESTADO, ENTRENAMIENTO, crate::estela::FICHERO] {
        let _ = std::fs::remove_file(dir.join(f));
    }
}

/// Con esta partida ya no queda nada pendiente.
pub fn olvidar(id: &str) {
    let _ = std::fs::remove_dir_all(carpeta(id));
}

/// Las partidas que dejó a medias la sesión anterior. Se llama al arrancar,
/// ANTES de que el monitor pueda empezar una nueva.
pub fn pendientes() -> Vec<String> {
    let Ok(entradas) = std::fs::read_dir(base()) else {
        return Vec::new();
    };
    entradas
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .collect()
}

// --- El vídeo ----------------------------------------------------------------

/// Cómo quedó un mp4 por dentro.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mp4 {
    /// Cerrado, con su índice.
    Entero,
    /// Cortado mientras se grababa (la luz, el servidor): por fragmentos. Se ve y
    /// se puede saltar, pero el reproductor tarda segundos en abrirlo.
    PorFragmentos,
    /// Sin índice (o no es un mp4): no lo abre nadie.
    Ilegible,
}

/// Recorre las cajas de primer nivel del mp4. Son tres lecturas en uno cerrado.
pub fn estado_mp4(ruta: &Path) -> Mp4 {
    let mirar = || -> std::io::Result<Mp4> {
        let mut f = std::fs::File::open(ruta)?;
        let total = f.metadata()?.len();
        let (mut pos, mut indice, mut datos) = (0u64, false, false);
        while pos + 8 <= total {
            f.seek(SeekFrom::Start(pos))?;
            let mut c = [0u8; 8];
            f.read_exact(&mut c)?;
            let mut n = u32::from_be_bytes([c[0], c[1], c[2], c[3]]) as u64;
            if n == 1 {
                let mut largo = [0u8; 8];
                f.read_exact(&mut largo)?;
                n = u64::from_be_bytes(largo);
            }
            match &c[4..] {
                b"moof" if indice => return Ok(Mp4::PorFragmentos),
                b"moov" => indice = true,
                b"mdat" => datos = true,
                _ => {}
            }
            // 0 = «hasta el final del fichero»: un mdat que nadie llegó a cerrar.
            if n < 8 {
                break;
            }
            pos = pos.saturating_add(n);
        }
        Ok(if indice && datos { Mp4::Entero } else { Mp4::Ilegible })
    };
    mirar().unwrap_or(Mp4::Ilegible)
}

/// ¿Lo tiene alguien abierto? Se pide en exclusiva, que es lo que Windows niega
/// mientras el grabador lo escribe.
fn en_uso(ruta: &Path) -> bool {
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(0);
    }
    // 32 = ERROR_SHARING_VIOLATION. Que no exista no es estar en uso.
    matches!(o.open(ruta), Err(e) if e.raw_os_error() == Some(32))
}

fn esperar_video(ruta: &Path, max: Duration) -> bool {
    let desde = Instant::now();
    while en_uso(ruta) {
        if desde.elapsed() >= max {
            return false;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    true
}

/// Rehace el índice de un vídeo cortado, para que abra como los demás. Es copiar
/// el fichero entero, así que nunca con una partida en marcha.
pub fn compactar_si_cortado(ffmpeg: &str, mp4: &Path, jugando: impl Fn() -> bool) {
    if estado_mp4(mp4) != Mp4::PorFragmentos {
        return;
    }
    while jugando() {
        std::thread::sleep(Duration::from_secs(20));
    }
    println!("El vídeo {} quedó cortado; se le rehace el índice.", mp4.display());
    crate::commands::rehacer_video(ffmpeg, mp4, None);
}

// --- Al arrancar -------------------------------------------------------------

/// Monta la partida de `pendiente` con lo que haya: su estado, o solo el vídeo si
/// no hay estado (o está dañado). `None` si no hay partida que enseñar.
///
/// `video` son los segundos del vídeo si sirve. Cuando lo hay manda él: el último
/// guardado puede ser de medio minuto antes de la caída.
fn montar(id: &str, pendiente: &Path, mp4: &Path, video: Option<f64>) -> Option<(MatchMetadata, Estado)> {
    let mut e: Estado = std::fs::read(pendiente.join(ESTADO))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if video.is_none() && e.segundos < MIN_SIN_VIDEO {
        return None;
    }
    e.id = id.to_string();
    if e.champion.is_empty() {
        e.champion = "Unknown".to_string();
    }
    if e.fecha.is_empty() {
        e.fecha = fecha_de(id, mp4);
    }
    let estela = crate::estela::cargar(pendiente).unwrap_or_default();
    let grabado = video.filter(|s| *s > 0.0).unwrap_or(e.segundos);
    let ruta = video.map(|_| mp4.to_string_lossy().to_string()).unwrap_or_default();
    Some((e.metadata(estela, grabado, grabado, ruta), e))
}

/// Cuándo se jugó: lo dice el id (`match_AAAAMMDD_HHMMSS`) y, si no, el vídeo.
fn fecha_de(id: &str, mp4: &Path) -> String {
    const FORMATO: &str = "%Y-%m-%d %H:%M:%S";
    if let Some(f) = fecha_del_id(id) {
        return f.format(FORMATO).to_string();
    }
    let t = std::fs::metadata(mp4).and_then(|m| m.modified()).unwrap_or_else(|_| std::time::SystemTime::now());
    chrono::DateTime::<chrono::Local>::from(t).format(FORMATO).to_string()
}

fn fecha_del_id(id: &str) -> Option<chrono::NaiveDateTime> {
    chrono::NaiveDateTime::parse_from_str(id, "match_%Y%m%d_%H%M%S").ok()
}

/// Segundos del vídeo de una partida, o `None` si no hay vídeo que se pueda ver.
fn segundos_de(ffmpeg: &str, mp4: &Path) -> Option<f64> {
    if estado_mp4(mp4) == Mp4::Ilegible {
        return None;
    }
    // Sin duración (ffmpeg no está) el vídeo vale igual: 0, y manda la del estado.
    Some(crate::proc::video_info(ffmpeg, &mp4.to_string_lossy()).and_then(|(_, _, d)| d).unwrap_or(0.0))
}

/// Vídeos de partida sin metadatos: los que dejaron las versiones que no
/// guardaban nada hasta el final. `dir` es la carpeta de grabaciones.
fn huerfanas(dir: &Path) -> Vec<String> {
    let Ok(entradas) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entradas
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        // Solo las que nombró la app: nada de adoptar carpetas del usuario.
        .filter(|id| fecha_del_id(id).is_some())
        .filter(|id| {
            let c = dir.join(id);
            !c.join(format!("{id}.json")).exists() && c.join(format!("{id}.mp4")).exists()
        })
        .collect()
}

/// Mete en la biblioteca las partidas que se quedaron a medias.
///
/// `ids` es lo que devolvió [`pendientes`] antes de arrancar el monitor. Todo va
/// en un hilo aparte: puede esperar a que se suelte un vídeo, y rehacer el índice
/// de uno cortado es copiarlo entero.
pub fn recuperar(app: tauri::AppHandle, ids: Vec<String>, partida: Arc<crate::commands::ActiveMatchState>) {
    std::thread::spawn(move || {
        let ffmpeg = crate::proc::ffmpeg(&app);
        let mut recuperadas: Vec<PathBuf> = Vec::new();

        for id in &ids {
            let pendiente = carpeta(id);
            let dir = crate::storage::get_videos_dir().join(id);
            if dir.join(format!("{id}.json")).exists() {
                // Se guardó y la app murió antes de tachar la copia.
                if !pendiente.join(SINCRONIZAR).exists() {
                    guardada(id, &jugador_de(&pendiente));
                }
                continue;
            }
            if !pendiente.join(ESTADO).exists() {
                // Guardada en su día y borrada después por el usuario.
                olvidar(id);
                continue;
            }
            let mp4 = dir.join(format!("{id}.mp4"));
            if !esperar_video(&mp4, ESPERA_VIDEO) {
                eprintln!("El vídeo de {id} sigue en uso; se recuperará en el próximo arranque.");
                continue;
            }
            let Some((mut m, e)) = montar(id, &pendiente, &mp4, segundos_de(&ffmpeg, &mp4)) else {
                olvidar(id);
                continue;
            };
            match guardar_partida(&mut m, &e) {
                Ok(()) => {
                    println!("Partida {id} recuperada: {:.0} s, {} sucesos, vídeo: {}.", m.game_duration, m.events.len(), !m.video_path.is_empty());
                    if let Some(a) = std::fs::read(pendiente.join(ENTRENAMIENTO))
                        .ok()
                        .and_then(|b| serde_json::from_slice::<AwarenessRecord>(&b).ok())
                    {
                        let _ = crate::awareness::save_record(&a);
                    }
                    guardada(id, &e.active_player);
                    recuperadas.push(mp4);
                }
                // Disco lleno, permisos…: la copia sigue ahí para el próximo arranque.
                Err(err) => eprintln!("No se pudo recuperar la partida {id}: {err}"),
            }
        }

        // Los vídeos de antes de que hubiera copia. Sin prisa: tras la primera
        // lista, que es lo que el usuario está esperando.
        tauri::async_runtime::block_on(crate::commands::esperar_primera_lista(Duration::from_secs(10)));
        for id in huerfanas(&crate::storage::get_videos_dir()) {
            // La que se está grabando ahora mismo también es un vídeo sin JSON.
            if carpeta(&id).exists() {
                continue;
            }
            let mp4 = crate::storage::get_videos_dir().join(&id).join(format!("{id}.mp4"));
            // El servidor de una versión anterior puede estar cerrándolo.
            if !esperar_video(&mp4, ESPERA_VIDEO) {
                continue;
            }
            // Los ilegibles se quedan fuera: sin vídeo ni datos no hay partida.
            let Some((mut m, e)) = montar(&id, &carpeta(&id), &mp4, segundos_de(&ffmpeg, &mp4)) else { continue };
            match guardar_partida(&mut m, &e) {
                Ok(()) => {
                    println!("Vídeo sin datos {id} añadido a la biblioteca.");
                    recuperadas.push(mp4);
                }
                Err(err) => eprintln!("No se pudo añadir {id} a la biblioteca: {err}"),
            }
        }

        if !recuperadas.is_empty() {
            // «done» hace que la interfaz relea la biblioteca.
            crate::commands::emit_maintenance(&app, "done", 0, 0);
            crate::commands::emit_recorder_alert(
                &app,
                "match_recovered",
                "An interrupted recording was recovered",
                Some(recuperadas.len().to_string()),
            );
        }
        let jugando = || partida.en_curso.load(std::sync::atomic::Ordering::SeqCst);
        for mp4 in &recuperadas {
            compactar_si_cortado(&ffmpeg, mp4, jugando);
        }
        tauri::async_runtime::block_on(sincronizar_pendientes(&app, &ids));
    });
}

fn jugador_de(pendiente: &Path) -> String {
    std::fs::read(pendiente.join(ESTADO))
        .ok()
        .and_then(|b| serde_json::from_slice::<Estado>(&b).ok())
        .map(|e| e.active_player)
        .unwrap_or_default()
}

/// Trae de Riot las partidas guardadas cuya sincronización se quedó a medias.
/// Solo con id exacto: emparejar por duración una partida cortada es inventar.
async fn sincronizar_pendientes(app: &tauri::AppHandle, ids: &[String]) {
    for id in ids {
        let marca = carpeta(id).join(SINCRONIZAR);
        let Ok(jugador) = std::fs::read_to_string(&marca) else { continue };
        let caducada = std::fs::metadata(&marca)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|t| t > Duration::from_secs(DIAS_PENDIENTE * 86_400));
        let falta = crate::storage::load_match_ligera(id)
            .is_some_and(|m| m.riot_match_id.is_none() && crate::riot_api::tiene_id_exacto(&m));
        if caducada || !falta {
            olvidar(id);
            continue;
        }
        let r = crate::commands::sincronizar_tras_partida(id, &jugador, true).await;
        match &r {
            Ok(m) => {
                let m = m.clone();
                let _ = tokio::task::spawn_blocking(move || crate::coach_plan::al_sincronizar(&m)).await;
                crate::commands::emit_maintenance(app, "done", 0, 0);
            }
            Err(e) => eprintln!("La partida {id} sigue sin datos de Riot: {e}"),
        }
        cerrar_sincronizacion(id, &r);
    }
}

/// Tacha la partida salvo que Riot aún no la haya publicado.
pub fn cerrar_sincronizacion(id: &str, r: &Result<MatchMetadata, String>) {
    if !matches!(r, Err(e) if e.starts_with(crate::riot_api::SYNC_PENDIENTE)) {
        olvidar(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporal(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("recuperacion-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn caja(tipo: &[u8; 4], cuerpo: usize) -> Vec<u8> {
        let mut v = ((cuerpo + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(tipo);
        v.resize(cuerpo + 8, 0);
        v
    }

    fn mp4(dir: &Path, cajas: &[Vec<u8>]) -> PathBuf {
        let r = dir.join("v.mp4");
        std::fs::write(&r, cajas.concat()).unwrap();
        r
    }

    fn estado() -> Estado {
        Estado {
            id: "match_20261202_214229".into(),
            champion: "Ahri".into(),
            active_player: "Prueba#EUW".into(),
            fecha: "2026-12-02 21:42:29".into(),
            segundos: 600.0,
            events: vec![
                MatchEvent::plain("GameStart", None, 0.0, "Game start".into()),
                MatchEvent::plain("ChampionKill", Some("kill"), 130.0, "x".into()),
            ],
            apm_samples: vec![(0.0, 0), (300.0, 500), (590.0, 1000)],
            gold_samples: (0..20).map(|i| (i as f64, 500.0 + i as f64)).collect(),
            teclas_camara: vec![100.0],
            game_time_offset: Some(-45.0),
            mouse_space: (2560, 1440),
            game_id: Some(123),
            queue_id: Some(420),
            platform_id: Some("EUW1".into()),
            ..Default::default()
        }
    }

    #[test]
    fn lo_guardado_vuelve_entero() {
        let d = temporal("ida-y-vuelta");
        let estela = vec![
            MouseEventData { t: 1.5, x: 10.0, y: 20.0, evt: "move".into() },
            MouseEventData { t: 2.0, x: 11.0, y: 21.0, evt: "right_click".into() },
        ];
        escribir_estado(&d, &estado(), &estela, None).unwrap();
        // El segundo guardado pisa al primero, que es lo que pasa cada 30 s.
        escribir_estado(&d, &estado(), &estela, None).unwrap();

        let v = d.join("no-existe.mp4");
        let (m, e) = montar("match_20261202_214229", &d, &v, None).unwrap();
        assert_eq!(m.champion, "Ahri");
        assert_eq!(m.date, "2026-12-02 21:42:29");
        assert_eq!(m.game_duration, 600.0);
        assert_eq!(m.video_path, "", "sin vídeo no se apunta a un fichero que no está");
        assert_eq!(m.mouse_events.len(), 2);
        assert_eq!(m.mouse_events[1].evt, "right_click");
        assert_eq!((m.game_id, m.queue, m.platform_id.as_deref()), (Some(123), Some(420), Some("EUW1")));
        // Tiempo de partida → tiempo de vídeo, como en el final normal.
        assert_eq!(m.video_offset, Some(45.0));
        assert_eq!(m.camera_snaps, vec![145.0]);
        assert!(m.apm > 0.0);
        assert_eq!(e.gold_samples.len(), 20);
        // Nadie contó el final: se pone el de respaldo y el resultado no se inventa.
        let fin = m.events.last().unwrap();
        assert_eq!((fin.r#type.as_str(), fin.subtype.as_deref()), ("GameEnd", Some("recording")));
        assert_eq!(m.result, "Unknown");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn con_video_manda_su_duracion() {
        let d = temporal("video");
        escribir_estado(&d, &estado(), &[], None).unwrap();
        let v = d.join("v.mp4");
        let (m, _) = montar("match_20261202_214229", &d, &v, Some(627.0)).unwrap();
        assert_eq!(m.game_duration, 627.0);
        assert_eq!(m.video_path, v.to_string_lossy());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn un_estado_danado_o_ausente_no_pierde_el_video() {
        let d = temporal("danado");
        std::fs::write(d.join(ESTADO), &b"{\"id\":\"match_2026"[..]).unwrap();
        let (m, _) = montar("match_20261202_214229", &d, &d.join("v.mp4"), Some(90.0)).unwrap();
        assert_eq!((m.champion.as_str(), m.date.as_str()), ("Unknown", "2026-12-02 21:42:29"));
        assert_eq!(m.game_duration, 90.0);
        // Y sin vídeo tampoco hay partida que enseñar.
        assert!(montar("match_20261202_214229", &d, &d.join("v.mp4"), None).is_none());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn el_resultado_sale_del_final_de_la_api() {
        let mut e = estado();
        e.events.push(MatchEvent::plain("GameEnd", Some("win"), 590.0, "fin".into()));
        let m = e.metadata(Vec::new(), 600.0, 600.0, String::new());
        assert_eq!(m.result, "Victory");
        assert_eq!(m.events.iter().filter(|x| x.r#type == "GameEnd").count(), 1);
    }

    #[test]
    fn distingue_un_mp4_entero_de_uno_cortado() {
        let d = temporal("mp4");
        // Como los deja el Hybrid MP4 de OBS, ffmpeg y la grabación cortada.
        let entero = mp4(&d, &[caja(b"ftyp", 28), caja(b"mdat", 900), caja(b"moov", 60)]);
        assert_eq!(estado_mp4(&entero), Mp4::Entero);
        let cortado = mp4(
            &d,
            &[caja(b"ftyp", 28), caja(b"free", 8), caja(b"moov", 60), caja(b"moof", 40), caja(b"mdat", 500), caja(b"moof", 40)],
        );
        assert_eq!(estado_mp4(&cortado), Mp4::PorFragmentos);
        // El de antes: un mdat de tamaño 0 (hasta el final) y ni rastro de moov.
        let mut abierto = caja(b"mdat", 500);
        abierto[..4].copy_from_slice(&[0; 4]);
        let sin_indice = mp4(&d, &[caja(b"ftyp", 24), caja(b"free", 0), abierto]);
        assert_eq!(estado_mp4(&sin_indice), Mp4::Ilegible);
        // El que escribe ffmpeg si la entrada acaba a mitad de un fotograma: un mdat de
        // tamaño «negativo» que se come el índice. Sustituir con él es perder el vídeo.
        let mut roto = caja(b"mdat", 500);
        roto[..4].copy_from_slice(&1u32.to_be_bytes());
        roto[8..16].copy_from_slice(&0xffff_ffff_bec1_5691u64.to_be_bytes());
        let negativo = mp4(&d, &[caja(b"ftyp", 24), roto, caja(b"moov", 60)]);
        assert_eq!(estado_mp4(&negativo), Mp4::Ilegible);
        assert_eq!(estado_mp4(&d.join("no-existe.mp4")), Mp4::Ilegible);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn solo_adopta_los_videos_de_partida_sin_datos() {
        let d = temporal("huerfanas");
        let poner = |id: &str, json: bool, video: &[Vec<u8>]| {
            let c = d.join(id);
            std::fs::create_dir_all(&c).unwrap();
            if !video.is_empty() {
                std::fs::write(c.join(format!("{id}.mp4")), video.concat()).unwrap();
            }
            if json {
                std::fs::write(c.join(format!("{id}.json")), "{}").unwrap();
            }
        };
        let bueno = [caja(b"ftyp", 8), caja(b"mdat", 90), caja(b"moov", 60)];
        poner("match_20260101_120000", false, &bueno);
        poner("match_20260101_130000", true, &bueno);
        poner("match_20260101_140000", false, &[]);
        poner("recortes", false, &bueno);
        assert_eq!(huerfanas(&d), vec!["match_20260101_120000".to_string()]);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn un_video_que_se_esta_escribiendo_no_se_toca() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = temporal("en-uso");
        let r = mp4(&d, &[caja(b"ftyp", 8)]);
        let f = std::fs::OpenOptions::new().write(true).share_mode(1).open(&r).unwrap();
        assert!(en_uso(&r));
        assert!(!esperar_video(&r, Duration::from_millis(10)));
        drop(f);
        assert!(!en_uso(&r));
        assert!(!en_uso(&d.join("no-existe.mp4")));
        std::fs::remove_dir_all(d).unwrap();
    }
}
