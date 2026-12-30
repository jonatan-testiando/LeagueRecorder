import { invoke } from "@tauri-apps/api/core";
import { MatchMetadata, AudioStatus, VideoSettings, Comment, MouseEventData } from "../types";

export const getRecordedMatches = async (): Promise<MatchMetadata[]> => {
  return await invoke<MatchMetadata[]>("get_recorded_matches");
};

/** Cambios de la lista de partidas respecto a lo que ya se tiene (ver el store). */
export interface CambiosLista {
  /** Ids de toda la lista, en orden (más reciente primero). */
  orden: string[];
  /** Partidas nuevas o cambiadas, con su versión. */
  cambiadas: { v: string; m: MatchMetadata }[];
}

/**
 * La lista de partidas, solo lo que cambió. `conocidas` es id → versión de lo
 * que ya se tiene; con `{}` llega entera. La lista NO trae `apm_series` ni
 * `item_purchases` (el reproductor los saca del detalle).
 */
export const getRecordedMatchesDelta = async (conocidas: Record<string, string>): Promise<CambiosLista> => {
  return await invoke<CambiosLista>("get_recorded_matches_delta", { conocidas });
};

/** Borrado por lotes en una sola llamada. Devuelve los ids que fallaron. */
export const deleteMatches = async (ids: string[]): Promise<string[]> => {
  return await invoke<string[]>("delete_matches", { ids });
};

/** Borra solo el vídeo; la partida y sus datos se quedan. Devuelve los ids que fallaron. */
export const deleteMatchVideos = async (ids: string[]): Promise<string[]> => {
  return await invoke<string[]>("delete_match_videos", { ids });
};

export const getRecorderStatus = async (): Promise<boolean> => {
  return await invoke<boolean>("get_recorder_status");
};

export const getAudioStatus = async (): Promise<AudioStatus> => {
  return await invoke<AudioStatus>("get_audio_status");
};

export const startManualRecording = async (id: string): Promise<string> => {
  return await invoke<string>("start_manual_recording", { id });
};

export const stopManualRecording = async (): Promise<void> => {
  return await invoke<void>("stop_manual_recording");
};

export const getVideoSettings = async (): Promise<VideoSettings> => {
  return await invoke<VideoSettings>("get_video_settings");
};

/** `resolution` es opcional: omitirlo deja la que ya estuviera guardada. */
export const setVideoSettings = async (
  fps: number,
  quality: string,
  resolution?: VideoSettings["resolution"]
): Promise<VideoSettings> => {
  return await invoke<VideoSettings>("set_video_settings", { fps, quality, resolution });
};

export interface DiskSpaceInfo {
  /** Lo que ocupa la carpeta de grabaciones. */
  used_bytes: number;
  /** La CUOTA configurada en ajustes, no el tamaño del disco. */
  total_bytes: number;
  /** Bytes libres reales del volumen donde se graba. 0 si no se pudo consultar. */
  free_bytes: number;
  /** Capacidad total de ese volumen. 0 si no se pudo consultar. */
  drive_total_bytes: number;
}

export const getDiskUsage = async (): Promise<DiskSpaceInfo> => {
  return await invoke<DiskSpaceInfo>("get_disk_usage");
};

/** Lo que borraría el borrado automático con unos límites, sin borrarlo. */
export const previewStorageLimits = async (
  maxStorageGb: number,
  autoPruneDays: number
): Promise<{ videos: number; bytes: number }> => {
  return await invoke("preview_storage_limits", { maxStorageGb, autoPruneDays });
};

/** Atajos globales. Se guardan en su propio fichero (`hotkeys.json`). */
export interface HotkeyConfig {
  /** Tecla que guarda los últimos 30 s del replay buffer. Por defecto "F8". */
  replay: string;
}

export const getHotkeys = async (): Promise<HotkeyConfig> => {
  return await invoke<HotkeyConfig>("get_hotkeys");
};

/** Rechaza si la tecla no se reconoce (letras, dígitos y F1–F12). */
export const setHotkeys = async (replay: string): Promise<HotkeyConfig> => {
  return await invoke<HotkeyConfig>("set_hotkeys", { replay });
};

/**
 * Aviso de la grabadora. Llega por el evento `recorder_alert`, que el backend
 * emite cuando una grabación no arranca, se muere sola, el disco se queda sin
 * sitio o se guarda (o falla) un clip del replay buffer.
 */
export interface RecorderAlert {
  kind:
    | "start_failed"
    | "stopped_unexpectedly"
    | "disk_low"
    | "disk_full"
    | "replay_saved"
    | "replay_failed"
    | "match_recovered";
  message: string;
  /** Motivo técnico, o la ruta del clip en `replay_saved`. */
  detail?: string;
}

/**
 * La partida que acaba de terminar. Llega por el evento `post_game`: una vez al
 * guardarla (`analyzing`) y otra al acabar la sincronización con Riot, que es
 * también su análisis (`ready`, con `status`).
 */
export interface PostGameEvent {
  match_id: string;
  stage: "analyzing" | "ready";
  status?: "ok" | "error";
  /** Clave estable del fallo, para traducirlo aquí. */
  reason?: "no_key" | "no_tag" | "not_published" | "not_found" | "failed";
  /** Motivo técnico, de respaldo para `failed`. */
  detail?: string;
}

export interface ErrorEvent {
  id: string;
  time: number;
  text: string;
  category: string;
}

export interface ErrorClipMetadata {
  path: string;
  name: string;
  match_id: string;
  size: number;
  note: string;
  events: ErrorEvent[];
  /**
   * Segundo del vídeo de origen en que empieza el recorte. Ausente en los clips
   * exportados antes de que se guardara: hasta entonces la posición se perdía al
   * exportar, así que un error marcado no podía volver a la línea de tiempo.
   */
  start_time?: number;
  /** Marcado como visto en la cola de revisión. */
  reviewed?: boolean;
}

export const exportErrorClip = async (matchId: string, videoPath: string, startTime: number, duration: number, note: string): Promise<string> => {
  return await invoke<string>("export_error_clip", { matchId, videoPath, startTime, duration, note });
};

/**
 * Comparte la petición en vuelo: si varias pantallas preguntan lo mismo a la
 * vez (al arrancar lo hacían tres), sale una sola llamada y todas reciben su
 * respuesta. `fresh` fuerza una llamada nueva: para justo después de cambiar
 * algo, cuando una respuesta que ya estaba en camino podría ser de antes.
 */
function compartida<T>(fn: () => Promise<T>): (fresh?: boolean) => Promise<T> {
  let enVuelo: Promise<T> | null = null;
  return (fresh = false) => {
    if (enVuelo && !fresh) return enVuelo;
    const p = fn().finally(() => {
      if (enVuelo === p) enVuelo = null;
    });
    enVuelo = p;
    return p;
  };
}

const errorClipsCompartida = compartida(() => invoke<ErrorClipMetadata[]>("get_all_error_clips"));

/** Recorre la carpeta de cada partida: las llamadas simultáneas se comparten. */
export const getAllErrorClips = (opts?: { fresh?: boolean }): Promise<ErrorClipMetadata[]> =>
  errorClipsCompartida(opts?.fresh);

export const updateErrorNote = async (path: string, note: string): Promise<void> => {
  return await invoke<void>("update_error_note", { path, note });
};

export const addErrorEvent = async (path: string, time: number, text: string, category: string): Promise<string> => {
  return await invoke<string>("add_error_event", { path, time, text, category });
};

export const deleteErrorEvent = async (path: string, eventId: string): Promise<void> => {
  return await invoke<void>("delete_error_event", { path, eventId });
};

/**
 * Edita una nota de un clip de error.
 *
 * `time` es opcional: omitirlo deja el instante como estaba. Mover una nota ya
 * no exige borrarla y volver a crearla (lo que le cambiaba el id).
 */
export const editErrorEvent = async (
  path: string,
  eventId: string,
  text: string,
  category: string,
  time?: number
): Promise<void> => {
  return await invoke<void>("edit_error_event", { path, eventId, text, category, time });
};

/** Borra un clip de error y su JSON (nota y sucesos marcados incluidos). */
export const deleteErrorClip = async (path: string): Promise<void> => {
  return await invoke<void>("delete_error_clip", { path });
};

export const toggleClipFavorite = async (path: string): Promise<boolean> => {
  return await invoke<boolean>("toggle_clip_favorite", { path });
};

/** Borra un recorte y su JSON de al lado (con él se va el estado de favorito). */
export const deleteClip = async (path: string): Promise<void> => {
  return await invoke<void>("delete_clip", { path });
};

/**
 * Progreso de una subida, evento `clip_upload_progress`.
 *
 * `path` dice de qué clip se habla (puede haber varias subidas a la vez) y
 * `total` viaja en cada aviso, así que entrar a mitad de subida basta para
 * pintar el porcentaje.
 */
export interface UploadProgress {
  path: string;
  sent: number;
  total: number;
}

export interface AppConfig {
  save_directory: string;
  riot_api_key: string;
  auto_dataset_generator: boolean;
  max_storage_gb: number;
  auto_prune_days: number;
  /** Idioma de la interfaz: "en" o "es". Se guarda en disco. */
  language: string;
  /** Tema de la interfaz: "dark", "light" o "system". Se guarda en disco. */
  theme: string;
  /** Tamaño de la interfaz (zoom de la ventana): 0 = automático según la
   *  pantalla, o el factor elegido. Lo aplica el backend al guardarlo. */
  ui_scale: number;
  /** HEREDADO: factor del minimapa de antes de leer los ajustes del juego. Lo
   *  usan solo las partidas antiguas; ya no se edita desde la UI. */
  minimap_scale: number;
  /** `MinimapScale` de League puesto a mano (0–3), o `null` para usar el que
   *  se lee del juego en cada partida. Manda sobre lo detectado. */
  minimap_scale_override: number | null;
  /** Plataforma de Riot ("la1", "euw1", "kr"…) o "auto" para sondearla. */
  riot_platform: string;
  /** La sondeada con "auto". Solo lectura desde la UI: la escribe el backend. */
  riot_platform_detected: string;
  /** Proxy que pone la clave de Riot por el usuario. Vacío = clave propia. */
  riot_proxy_url: string;
  /** Si el asistente de primer arranque ya se completó. */
  onboarding_done: boolean;
  /**
   * Carpeta espejo donde se copia el JSON de cada partida al guardarlo. Vacío =
   * desactivado. Apuntándola a OneDrive/Drive se obtiene copia en la nube: sólo
   * viajan los metadatos (notas, comentarios, revisados), nunca los vídeos.
   */
  backup_mirror_dir: string;
  /** Medir cada partida con su vídeo al terminar, sin pulsar nada. */
  analyze_after_game: boolean;
}

/** Las plataformas que acepta el backend, con su etiqueta para la UI. */
export const RIOT_PLATFORMS: { code: string; label: string }[] = [
  { code: "la1", label: "LAN" },
  { code: "la2", label: "LAS" },
  { code: "na1", label: "NA" },
  { code: "br1", label: "BR" },
  { code: "euw1", label: "EUW" },
  { code: "eun1", label: "EUNE" },
  { code: "tr1", label: "TR" },
  { code: "ru", label: "RU" },
  { code: "kr", label: "KR" },
  { code: "jp1", label: "JP" },
  { code: "oc1", label: "OCE" },
  { code: "ph2", label: "PH" },
  { code: "sg2", label: "SG" },
  { code: "th2", label: "TH" },
  { code: "tw2", label: "TW" },
  { code: "vn2", label: "VN" },
  { code: "me1", label: "ME" },
];

/** "euw1" → "EUW". Devuelve el propio código si no está en la lista. */
export const platformLabel = (code: string): string =>
  RIOT_PLATFORMS.find((p) => p.code === code)?.label ?? code.toUpperCase();

/** Ajustes del HUD de League que deciden dónde está el minimapa
 *  (`ajustes_juego::HudSettings`). */
export interface HudSettings {
  /** `HUD.MinimapScale`, de 0 a 3 (1 por defecto). */
  minimap_scale: number;
  /** `HUD.FlipMiniMap`: minimapa a la izquierda. */
  flip_minimap: boolean;
  global_scale?: number;
  width?: number;
  height?: number;
  /** 0 pantalla completa, 1 ventana, 2 sin bordes. */
  window_mode?: number;
  /** Carpeta de League de la que se leyó. */
  install_dir: string;
}

/** Lo que se detectaría si empezara una partida ahora. `hud` es `null` si no se
 *  encuentra League o no se pueden leer sus ajustes. */
export const getMinimapDetection = async (): Promise<{ hud: HudSettings | null }> => {
  return await invoke<{ hud: HudSettings | null }>("get_minimap_detection");
};

/** La escala que daría «Automático» en esta pantalla y la que hay puesta. */
export const getUiScale = async (): Promise<{ auto: number; efectiva: number }> => {
  return await invoke<{ auto: number; efectiva: number }>("get_ui_scale");
};

export const getAppConfig = async (): Promise<AppConfig> => {
  return await invoke<AppConfig>("get_app_config");
};

/**
 * Guarda SOLO los campos que se pasen.
 *
 * Era posicional y con siete argumentos: quien olvidaba uno lo reseteaba sin
 * enterarse (así se perdía la calibración del minimapa al cambiar de idioma).
 * Con un parche, lo que no se menciona no se toca.
 */
export const setAppConfig = async (patch: Partial<AppConfig>): Promise<void> => {
  return await invoke<void>("set_app_config", { patch });
};

export interface ProcessVodResponse {
  success: boolean;
  message: string;
  metadata: any | null;
}

export const processVod = async (videoPath: string): Promise<ProcessVodResponse> => {
  return await invoke<ProcessVodResponse>("process_vod", { videoPath });
};

export const cancelVod = async (): Promise<void> => {
  return await invoke<void>("cancel_vod");
};

// Detalle de una partida/VOD. Ya NO trae la estela del ratón (mouse_events):
// esa llega aparte y en binario con `getMatchTrail`.
export const getMatchDetails = async (id: string): Promise<MatchMetadata | null> => {
  return await invoke<MatchMetadata | null>("get_match_details", { id });
};

/**
 * La estela del ratón de una partida, decodificada de `estela.bin`.
 *
 * Llega como bytes (formato en src-tauri/src/estela.rs): cabecera con la tabla
 * de tipos de evento y luego las columnas t, x, y en f64 alineadas a 8 y el
 * índice del tipo en u8. Antes viajaba como 2 MB de JSON dentro del detalle.
 */
export const getMatchTrail = async (matchId: string): Promise<MouseEventData[]> => {
  const crudo = await invoke<ArrayBuffer | Uint8Array | number[]>("get_match_trail", { matchId });
  const buf =
    crudo instanceof ArrayBuffer
      ? crudo
      : crudo instanceof Uint8Array
        ? crudo.slice().buffer
        : new Uint8Array(crudo).buffer;
  return decodificarEstela(buf);
};

export function decodificarEstela(buf: ArrayBuffer): MouseEventData[] {
  const v = new DataView(buf);
  const firma = String.fromCharCode(v.getUint8(0), v.getUint8(1), v.getUint8(2), v.getUint8(3));
  if (firma !== "WDES") throw new Error("no es un fichero de estela");
  const version = v.getUint32(4, true);
  if (version !== 1) throw new Error(`versión de estela desconocida: ${version}`);
  const nTipos = v.getUint32(8, true);
  let pos = 12;
  const tipos: string[] = [];
  const dec = new TextDecoder();
  for (let i = 0; i < nTipos; i++) {
    const n = v.getUint8(pos);
    tipos.push(dec.decode(new Uint8Array(buf, pos + 1, n)));
    pos += 1 + n;
  }
  const n = v.getUint32(pos, true);
  pos += 4;
  pos += (8 - (pos % 8)) % 8;
  const t = new Float64Array(buf, pos, n);
  const x = new Float64Array(buf, pos + 8 * n, n);
  const y = new Float64Array(buf, pos + 16 * n, n);
  const evt = new Uint8Array(buf, pos + 24 * n, n);
  const out: MouseEventData[] = new Array(n);
  for (let i = 0; i < n; i++) out[i] = { t: t[i], x: x[i], y: y[i], evt: tipos[evt[i]] ?? "" };
  return out;
}

// Persiste los comentarios (con marca de tiempo) de una partida en su JSON.
export const saveMatchComments = async (matchId: string, comments: Comment[]): Promise<void> => {
  return await invoke<void>("save_match_comments", { matchId, comments });
};

// Rellena el scoreboard (10 jugadores) de una partida ya sincronizada con Riot.
export const syncMatchNow = async (matchId: string): Promise<MatchMetadata> => {
  return await invoke<MatchMetadata>("sync_match_now", { matchId });
};

/**
 * Estado del cliente de League (LCU), de `lcu.rs`. Llega también por el evento
 * `lcu-status` cada vez que cambia (el backend sondea cada 2 s).
 */
export interface LcuStatus {
  /** Hay un cliente abierto que contesta. */
  connected: boolean;
  /** Fase de gameflow tal cual: "None", "Lobby", "ChampSelect", "InProgress"… */
  phase: string | null;
  /** `gameId` de la partida; solo desde que empieza hasta la post-partida. */
  game_id: number | null;
  queue_id: number | null;
  /** Mapa de la cola: 11 la Grieta, 12 el Abismo. */
  map_id: number | null;
  /** "LA1", "EUW1"… */
  platform_id: string | null;
}

export const getLcuStatus = async (): Promise<LcuStatus> => {
  return await invoke<LcuStatus>("get_lcu_status");
};

/* ------------------------------------------------- selección de campeón */

/** Puesto de Match-V5: TOP, JUNGLE, MIDDLE, BOTTOM, UTILITY. */
export type LanePosition = "TOP" | "JUNGLE" | "MIDDLE" | "BOTTOM" | "UTILITY";

/** El orden de `ChampSelectEnemy.lanes`. */
export const LANE_ORDER: LanePosition[] = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];

/** Tu historial contra un campeón (`champ_select::Contra`). */
export interface ChampSelectRecord {
  games: number;
  wins: number;
  /** WPA medio por partida (0-1), sobre `wpa_games` partidas. */
  wpa: number | null;
  wpa_games: number;
  deaths: number;
  /** Las que más te costaron en esas partidas, de mayor a menor. */
  plays: CoachPlay[];
}

/** Un rival en la selección. Solo el campeón: nunca quién es. */
export interface ChampSelectEnemy {
  /** null mientras no fija. */
  champion: string | null;
  /** Probabilidad de cada puesto, en el orden de `LANE_ORDER`. */
  lanes: number[];
  /** El puesto que juega, si llega al 50 %. */
  likely: LanePosition | null;
  /** Contra él de rival de carril, en tu rol. */
  as_rival: ChampSelectRecord | null;
  /** Contra él en cualquier puesto del otro equipo, en tu rol. */
  as_enemy: ChampSelectRecord | null;
}

export interface ChampSelectPoolRow {
  champion: string;
  games: number;
  wins: number;
  /** Victorias / partidas, tal cual. */
  wr: number;
  /** El WR de la tier: encogido hacia tu media con el peso de 50 partidas. */
  adjusted: number;
  /** "S+", "S", "A+", "A", "B", "C", "D" o "INT" (los cortes de iTero). */
  tier: string;
  wpa: number | null;
  /** Menos de 15 partidas. */
  short: boolean;
}

export interface ChampSelectView {
  /** `timer.phase`: "PLANNING", "BAN_PICK", "FINALIZATION"… */
  phase: string | null;
  queue_id: number | null;
  /** false en ARAM, Arena…: sin carriles de los que hablar. */
  rift: boolean;
  role: LanePosition | null;
  /** "assigned" (lo dio el cliente), "chosen" (elegido aquí) o "usual" (el que más juegas). */
  role_source: "assigned" | "chosen" | "usual" | null;
  my_champion: string | null;
  my_locked: boolean;
  enemies: ChampSelectEnemy[];
  /** Índice en `enemies` de tu rival de carril. */
  rival: number | null;
  rival_probability: number | null;
  bans: string[];
  pool: {
    games: number;
    /** Tu WR en el rol, encogido hacia el 50 %. */
    mean: number;
    rows: ChampSelectPoolRow[];
    /** Campeones con menos de 3 partidas, que no se listan. */
    hidden: number;
  };
  ban_ideas: { champion: string; games: number; losses: number }[];
  /** Tus partidas que cuentan, en todos los roles. */
  games: number;
}

/**
 * La vista de la selección de campeón en curso (`champ_select.rs`), o null
 * fuera de ella. `role` es el rol que el usuario haya puesto a mano. El evento
 * `champ-select` (`{ active }`) avisa de cada cambio.
 */
export const getChampSelect = async (role?: LanePosition | null): Promise<ChampSelectView | null> => {
  return await invoke<ChampSelectView | null>("get_champ_select", { role: role ?? null });
};

/** Pone la ventana delante sin quitarle el foco a nadie. "raised", "front"
 *  (ya lo estaba), "covers" (taparía la ventana en uso) o "failed". */
export const champSelectBringForward = async (): Promise<string> => {
  return await invoke<string>("champ_select_bring_forward");
};

// Comprueba la clave de Riot ya guardada. Resuelve si sirve, y rechaza con el
// motivo si no.
// Al arrancar la preguntan tres sitios a la vez (banner, Hoy y la píldora de
// captura): se comparte la llamada en vuelo. Tras guardar una clave nueva hay
// que pasar `fresh`, o podría llegar la respuesta de la clave anterior.
const riotKeyCompartida = compartida(() => invoke<void>("check_riot_key"));
export const checkRiotKey = (opts?: { fresh?: boolean }): Promise<void> => riotKeyCompartida(opts?.fresh);

// Una muerte concreta y lo que costó: en tiempo fuera de la partida y en
// probabilidad de victoria (`muertes.rs`).
export interface DeathCost {
  minute: number;
  seconds_dead: number;
  /** Lo que costó a tu equipo en probabilidad de victoria (0-1): la muerte más
   *  su parte de lo que el rival tomó en los 60 s siguientes. Nunca positivo. */
  wpa: number;
  /** La muerte sola. */
  wpa_death: number;
  /** Su parte del objetivo rival de después. */
  wpa_objective: number;
  /** El objetivo que más pesó de esos ("dragon", "tower"…), como `Play.kind`. */
  objective: string | null;
  /** Por qué fue cara. Ver `DeathTag`; puede llegar alguna que la UI no conozca. */
  tags: string[];
}

/** Las etiquetas de una muerte. Las dos últimas sólo existen para quien grabó. */
export type DeathTag =
  | "jungla"
  | "fuera_de_zona"
  | "bajo_torre_pre14"
  | "poco_dano_devuelto"
  | "sin_mirar_mapa"
  | "desde_niebla";

/** Lo que una jugada movió la probabilidad de victoria (`winprob.rs`). */
export interface Play {
  /** Segundos de partida. */
  time: number;
  /** "kill", "execution", "tower", "inhibitor", "plate", "dragon", "baron", "herald", "grubs". */
  kind: string;
  team_id: number;
  /** Probabilidad de victoria de `team_id` antes y después. */
  before: number;
  after: number;
  /** `after - before`, desde la óptica de `team_id`. */
  wpa: number;
  /** `[participant_id, fracción]`. */
  shares: [number, number][];
  /** Quién lo pagó (asesinatos y ejecuciones). */
  victim: number | null;
}

/** Probabilidad de victoria en un fotograma de minuto. */
export interface WpPoint {
  time: number;
  /** De que gane el equipo 100; la del 200 es `1 - p100`. */
  p100: number;
}

export interface MatchPlays {
  self_participant_id: number | null;
  plays: Play[];
  curve: WpPoint[];
}

// Jugadas y curva de probabilidad de una partida ya sincronizada. Sólo lee lo
// que hay en disco y lo cachea en `plays_v2.json`.
export const getMatchPlays = async (matchId: string): Promise<MatchPlays> => {
  return await invoke<MatchPlays>("get_match_plays", { matchId });
};

/** Las categorías de pérdida del coach (`coach.rs`). Las seis primeras son las
 *  etiquetas de muerte; las dos de vídeo se comparan con tu propia media. */
export type CoachCategory = DeathTag | "antes_de_objetivo" | "ausente_objetivo" | "tirada";

/** Una de las jugadas que más te costaron de una fila. */
export interface CoachPlay {
  match_id: string;
  champion: string;
  date: string;
  /** Segundos de partida. */
  time: number;
  /** Segundos de vídeo; null si la partida no conserva su vídeo. */
  video_time: number | null;
  /** Lo que cargó en la categoría, en probabilidad de victoria (0-1). */
  lost: number;
  /** "death", o "objective": un objetivo rival que se hizo sin ti. */
  kind: string;
  killer: string | null;
  /** En una muerte, el objetivo rival de después; en un objetivo, cuál fue. */
  objective: string | null;
  /** En un objetivo: "far", "base" o "dead". */
  state: string | null;
}

/** Una categoría en un tramo (0-7, 7-14, 14-21, 21-28, 28+), o en toda la
 *  partida con `tramo: null`. Todo en probabilidad de victoria por partida. */
export interface CoachRow {
  category: CoachCategory;
  tramo: number | null;
  /** Partidas en las que se pudo medir. */
  games: number;
  plays: number;
  user: number;
  base: number | null;
  /** `user - base`: positivo es perder más de lo normal. */
  excess: number | null;
  /** "corpus" (tu rol y rango) u "own" (tu propia media, las de vídeo). */
  baseline: "corpus" | "own" | null;
  /** Sólo las de vídeo: en qué parte de tus muertes se dio, y en qué parte se
   *  habría dado con tu media. Su cociente es el lift. */
  rate_deaths: number | null;
  rate_any: number | null;
  worst: CoachPlay[];
  /** Las peores de entre las que conservan su vídeo: las que se reproducen. */
  watch: CoachPlay[];
}

export interface CoachTramo {
  tramo: number;
  games: number;
  wpa: number;
  /** Media de tus percentiles frente a tu rol y franja. */
  percentile: number | null;
}

export interface CoachSummary {
  games: number;
  /** La franja de rango más frecuente de tus partidas ("bajo"/"medio"/"alto"). */
  band: string | null;
  band_uniform: boolean;
  min_games: number;
  rows: CoachRow[];
  /** La categoría × tramo con más pérdida por encima de su baremo. */
  focus: CoachRow | null;
  tramos: CoachTramo[];
}

// Categorías, baremos y foco de todas tus partidas. Cachea por partida en
// `coach_v2.json`.
export const getCoachSummary = async (): Promise<CoachSummary> => {
  return await invoke<CoachSummary>("get_coach_summary");
};

/** Una jugada que te costó en una partida, ya en sus categorías (`coach::Jugada`). */
export interface CoachMatchPlay {
  /** Segundos de partida. */
  time: number;
  /** "death", o "objective": un objetivo rival que se hizo sin ti. */
  kind: string;
  killer: string | null;
  /** En una muerte, el objetivo rival de después; en un objetivo, cuál fue
   *  ("dragon", "baron", "herald", "grubs"). */
  objective: string | null;
  /** En un objetivo: "far", "base" o "dead". */
  state: string | null;
  /** Lo que costó, en probabilidad de victoria (0-1), ≥ 0. En un objetivo, tu
   *  parte: se reparte entre los aliados que faltaban. */
  lost: number;
  /** `[categoría, lo que carga en ella]`. */
  charges: [CoachCategory, number][];
  /** Categorías de vídeo con la probabilidad de la condición en su tramo. */
  expected: [CoachCategory, number][];
}

/** Lo que el coach cobró en una partida (`coach::PartidaCoach`). */
export interface CoachMatch {
  match_id: string;
  date: string;
  champion: string;
  role: string;
  band: string | null;
  /** Segundos de partida. */
  duration: number;
  /** null si la partida no conserva su vídeo. */
  video_offset: number | null;
  /** De dónde sale tu posición en los objetivos: el minimapa del vídeo
   *  ("video") o la de Riot una vez por minuto ("minute"). */
  positions: "video" | "minute";
  plays: CoachMatchPlay[];
  wpa_tramo: number[];
  own_rate: Record<string, (number | null)[]>;
}

// Las jugadas del coach de una partida, con la caché del resumen. null si la
// partida no entra en el coach (un VOD, ARAM…) o aún no está sincronizada.
export const getMatchCoach = async (matchId: string): Promise<CoachMatch | null> => {
  return await invoke<CoachMatch | null>("get_match_coach", { matchId });
};

/** Cómo saliste de la fase de líneas: el oro con tu rival al 14 frente a los
 *  terciles del corpus para tu rol (`estado_partida.rs`). */
export type LaneState = "ahead" | "even" | "behind";

/** Por dónde fue la probabilidad de victoria de tu equipo (0-1). */
export interface GameCourse {
  max: number;
  /** Segundos de partida. */
  max_time: number;
  min: number;
  min_time: number;
  /** Llegó al 65 %, y lo perdió. */
  had_lead: boolean;
  thrown: boolean;
  /** Cayó al 35 %, y lo ganó. */
  was_behind: boolean;
  comeback: boolean;
}

export interface GameState {
  match_id: string;
  role: string;
  win: boolean;
  gold_diff_14: number | null;
  state: LaneState | null;
  /** null sin jugadas guardadas o en una partida de menos de 15 minutos. */
  course: GameCourse | null;
}

/** Las líneas del corpus con las que se comparan tus partidas. */
export interface GameStateCorpus {
  /** Rol → [corte bajo, corte alto] del oro al 14. */
  cuts: Record<string, [number, number]>;
  /** Rol → victorias (0-1) por delante, igualado y por detrás. */
  win_by_state: Record<string, [number, number, number]>;
  /** Franja ("" = corpus entero) → de las partidas con un equipo al 65 %,
   *  cuántas acaban del otro lado. Es la tasa de tiradas y la de remontadas. */
  flip: Record<string, number>;
  /** Victorias por tramo de nota: 0-20 … 80-100. */
  win_by_score: number[];
  /** Victorias del MVP de la partida. */
  mvp_win: number;
}

export interface GameStates {
  games: GameState[];
  corpus: GameStateCorpus;
}

// Estado al 14 y rumbo de todas tus partidas del coach, con las líneas del
// corpus. Lee las jugadas cacheadas de cada partida (`plays_v2.json`).
export const getGameStates = async (): Promise<GameStates> => {
  return await invoke<GameStates>("get_game_states");
};

/** El título de un jugador en el marcador (`titulos.rs`). Sin `metric`, no
 *  tuvo ningún extremo. */
export interface PlayerTitle {
  participant_id: number;
  role: string;
  metric: string | null;
  side: "high" | "low" | null;
  value: number | null;
  /** 0-100, entre los de su puesto y su franja. */
  percentile: number | null;
}

// Un título por jugador de una partida sincronizada. Vacío en las de menos de
// 15 minutos.
export const getMatchTitles = async (matchId: string): Promise<PlayerTitle[]> => {
  return await invoke<PlayerTitle[]>("get_match_titles", { matchId });
};

/** Una partida del plan del coach (`coach_plan.rs`), o de su «antes». */
export interface CoachPlanGame {
  match_id: string;
  date: string;
  champion: string;
  /** Lo que te costó el foco (0-1). null si esta partida no lo mide (acabó
   *  antes del tramo, o falta el vídeo que pide la categoría): no cuenta. */
  cost: number | null;
  /** Jugadas que cargaron en el foco. */
  plays: number;
  /** Su baremo en esta partida (el del corpus o tu media). */
  base: number | null;
}

export type CoachVerdict = "improved" | "same" | "worse" | "short_sample";

/** Antes frente a después, al cerrar el plan. Todo en probabilidad de victoria
 *  por partida. */
export interface CoachPlanResult {
  before: number;
  after: number;
  n_before: number;
  n_after: number;
  /** Después − antes, tal cual: negativo es que ahora te cuesta menos. */
  diff: number;
  /** Lo que se esperaba después sin cambiar nada: el foco se eligió por ser lo
   *  peor y baja solo (regresión a la media). */
  expected: number;
  /** Después − esperado: lo que se atribuye al plan. El veredicto sale de aquí. */
  effect: number;
  /** Intervalo de `effect` al `level`; null con menos de dos partidas en algún
   *  lado. */
  low: number | null;
  high: number | null;
  level: number;
  /** «Igual» exige que el intervalo quepa en ± esto (la mitad de lo esperado). */
  relevant: number;
  verdict: CoachVerdict;
}

export interface CoachPlan {
  id: string;
  category: CoachCategory;
  tramo: number;
  status: "active" | "closed" | "abandoned";
  /** Mismo formato que `MatchMetadata.date`. */
  started_at: string;
  /** La última partida antes de empezar: la marca «empezaste aquí». */
  start_match: string | null;
  target: number;
  /** Las de antes, de la más antigua a la más reciente. */
  before: CoachPlanGame[];
  before_cost: number;
  before_base: number | null;
  /** Errores típicos que se espera que baje solo (0 si el foco no era uno de
   *  los candidatos del coach al empezar). */
  regression: number;
  /** Lo que se espera que cueste por partida sin cambiar nada. */
  expected_cost: number;
  /** Las del plan, en el orden en que llegaron; las de `cost: null` no cuentan. */
  games: CoachPlanGame[];
  /** Coste medio de las que cuentan, mientras dura. */
  after_cost: number | null;
  ended_at: string | null;
  result: CoachPlanResult | null;
}

/** El foco que se propone empezar: el de ahora, o el siguiente si el último
 *  plan ya lo mejoró. */
export interface CoachPlanProposal {
  row: CoachRow;
  /** Partidas que serían el antes, y su coste medio. */
  before_games: number;
  before_cost: number;
  /** Es el foco del último plan. */
  repeat: boolean;
}

export interface CoachPlanState {
  /** "few_games": nunca hubo plan y no hay `min_before` partidas para uno. */
  state: "active" | "closed" | "abandoned" | "few_games" | "no_plan";
  active: CoachPlan | null;
  /** Los acabados (cerrados o abandonados), el último primero. */
  history: CoachPlan[];
  target: number;
  min_before: number;
  /** Tus partidas que cuentan para el coach. */
  games: number;
  /** Sólo sin plan en curso. */
  proposal: CoachPlanProposal | null;
}

/** Las claves de error de los comandos del plan. */
export type CoachPlanError = "active_plan" | "no_active_plan" | "few_games" | "no_focus" | "bad_focus" | "newer_schema";

// El plan en curso, los acabados y, sin plan, el foco que se propone. Al
// pedirlo mete en el plan las partidas sincronizadas que falten.
export const getCoachPlan = async (): Promise<CoachPlanState> => {
  return await invoke<CoachPlanState>("get_coach_plan");
};

// Empieza un plan de diez partidas. Sin foco, el foco actual del coach.
export const startCoachPlan = async (category?: CoachCategory, tramo?: number): Promise<CoachPlanState> => {
  return await invoke<CoachPlanState>("start_coach_plan", { category: category ?? null, tramo: tramo ?? null });
};

export const abandonCoachPlan = async (): Promise<CoachPlanState> => {
  return await invoke<CoachPlanState>("abandon_coach_plan");
};

// Reparto de crédito de un jugador. `killing_blow_gold` es lo que ve un KDA (oro
// de kills por rematar); `damage_credit_gold` es ese mismo oro repartido por el
// daño que puso cada uno, y `credit_gap` la diferencia entre ambos.
export interface PlayerCredit {
  participant_id: number;
  champion: string;
  team_id: number;
  kills: number;
  deaths: number;
  assists: number;
  killing_blow_gold: number;
  damage_credit_gold: number;
  credit_gap: number;
  /** Oro de objetivos y estructuras que le corresponde. */
  objective_gold: number;
  /** Asesinatos + objetivos: el primer numero unico por jugador. */
  total_value: number;
  /** Probabilidad de victoria aportada. La moneda comun: sabe que una torre en
   *  el minuto 30 vale mas que la misma torre en el 10. */
  wpa: number;
  /** De donde salio ese WPA. Las cuatro partes suman `wpa`: un puesto no dice
   *  nada, pero "aportaste mucho y moriste mucho" si. */
  wpa_kills: number;
  wpa_objectives: number;
  wpa_structures: number;
  /** Lo que costaron tus muertes. Nunca positivo. */
  wpa_deaths: number;
  /** Puesto: TOP, JUNGLE, MIDDLE, BOTTOM, UTILITY. */
  role: string;
  /** Percentil de su WPA dentro de su rol (0-100). El unico numero comparable
   *  entre puestos: el techo de un support es mas bajo que el de un carry. */
  role_percentile: number;
  death_gold_given: number;
  time_dead: number;
  deaths_detail: DeathCost[];
  damage_participation: number;
  mean_damage_share: number;
}

// Reparto de crédito de los 10 jugadores. Tira de caché en disco: tras la primera
// vez no gasta cuota de la API.
export const getMatchAttribution = async (matchId: string): Promise<PlayerCredit[]> => {
  return await invoke<PlayerCredit[]>("get_match_attribution", { matchId });
};

// Un tramo con más rivales encima que aliados, y lo que el equipo sacó lejos de
// allí mientras tanto. `start`/`end` van en segundos del VÍDEO, no de la partida.
export interface PressureWindow {
  participant_id: number;
  champion: string;
  start: number;
  end: number;
  /** Suma de confianzas, así que puede ser 3.4: la posición no es certeza. */
  max_enemies: number;
  enemy_count: number;
  x: number;
  y: number;
  /** Carril en el que te sujetaron: "top", "mid", "bot" — o null si fue lejos
   *  de los tres (jungla profunda, base). */
  lane: string | null;
  died: boolean;
  gold_elsewhere: number;
  /** Probabilidad de victoria que tu equipo gano lejos de ti. Se ENSENA aparte,
   *  no se suma al wpa del jugador: los que ejecutaron ya la tienen. */
  wpa_elsewhere: number;
  towers_elsewhere: number;
  inhibs_elsewhere: number;
  plates_elsewhere: number;
  epics_elsewhere: number;
  /** Si los limites se afinaron con el video. Si es false, la duracion es una
   *  cota inferior: la API solo da una posicion por minuto. */
  from_video: boolean;
  gains: PressureEvidence[];
  losses: PressureEvidence[];
  death_gold: number;
  /** Veredicto del valor neto ("good" | "even" | "bad"). Las cachés viejas
   *  traían los otros cuatro; se recalculan solas al subir la versión. */
  assessment: "good" | "even" | "bad" | "no_gain" | "cost_without_gain" | "gain_without_observed_cost" | "mixed";
  game_start: number;
  game_end: number;
  /** Rivales que tuviste encima y cuánto tiempo cada uno. */
  ties?: EnemyTie[];
  /** Lo que valió el episodio en oro. Ver src-tauri/src/pressure_value.rs. */
  value?: PressureValue;
  /** Lo que el rival sacó lejos mientras tanto: contexto, no se resta. */
  context?: PressureEvidence[];
}

export interface EnemyTie {
  participant_id: number;
  champion: string;
  seconds: number;
  farm_gold: number;
}

export interface PressureValue {
  /** Suma de los segundos de cada rival atado. */
  enemy_seconds: number;
  farm_denied: number;
  own_farm_lost: number;
  death_farm_lost: number;
  /** Kills de tu equipo en el sitio menos muertes de tu equipo en el sitio. */
  local_gold: number;
  team_elsewhere: number;
  enemy_elsewhere: number;
  net: number;
  verdict: "good" | "even" | "bad";
  /** Jungla con ruta medida: fracción del episodio con algún campamento tuyo
   *  esperándote. `own_farm_lost` ya va multiplicado por ella. */
  camps_waiting?: number | null;
}

export interface PressureEvidence {
  id: string;
  time: number;
  game_time: number;
  kind: "kill" | "death" | "tower" | "inhibitor" | "plate" | "epic";
  gold: number;
  after_episode: boolean;
  /** Pasó donde estabas tú (resultado de la pelea), no lejos. */
  local?: boolean;
  /** Dónde pasó, en coordenadas de juego (de la timeline de Riot). Las
   *  cachés anteriores no lo traen. */
  x?: number | null;
  y?: number | null;
}

export interface PressureEpisode {
  match_id: string;
  date: string;
  game_start: number;
  game_end: number;
  window: PressureWindow;
}

// Pide que se procese el video de la partida para sacar posiciones densas del
// minimapa (dos por segundo, frente a una por minuto de la API). Vuelve
// enseguida: el trabajo va por detras y tarda ~2 min.
/** Un lote de partidas midiéndose con el vídeo, una detrás de otra. */
export interface MinimapBatch {
  total: number;
  hechas: number;
  fallidas: number;
  /** Id de la partida que se está procesando ahora. */
  actual: string | null;
  activo: boolean;
}

export interface MinimapBatchStatus {
  /** Partidas propias sincronizadas que se pueden medir y aún no lo están. */
  pending: number;
  /** Medidas con el detector anterior (sin el recuadro de la cámara) o con otro recorte del minimapa. */
  outdated?: number;
  /** De `outdated`, las que sólo están mal por el recorte (otra escala de minimapa). */
  other_crop?: number;
  /** Sin el HUD leído (vida y efectos, para "Golpes que te comes"). */
  hud_pending?: number;
  batch: MinimapBatch | null;
}

export const getMinimapBatch = async (): Promise<MinimapBatchStatus> =>
  await invoke<MinimapBatchStatus>("get_minimap_batch");

/** Mide con el vídeo todas las que faltan. El avance llega por `minimap_batch`. */
export const processMissingMinimaps = async (): Promise<MinimapBatch> =>
  await invoke<MinimapBatch>("process_missing_minimaps");

export const cancelMissingMinimaps = async (): Promise<void> =>
  await invoke<void>("cancel_missing_minimaps");

export const processMatchMinimap = async (matchId: string): Promise<void> => {
  return await invoke<void>("process_match_minimap", { matchId });
};

/** El hueco ciego por carril de UNA partida, para la tendencia de Patrones. */
export interface ZoneHistoryRow {
  match_id: string;
  date: string;
  /** [top, mid, bot], en segundos. */
  gaps: [number, number, number];
  looks: [number, number, number];
}

export const getCameraZoneHistory = async (): Promise<ZoneHistoryRow[]> => {
  return await invoke<ZoneHistoryRow[]>("get_camera_zone_history");
};

/** Lo que compró tu presencia, sumado entre partidas (sólo caché de Riot). */
export interface PressureSummary {
  games: number;
  windows: number;
  wpa: number;
  towers: number;
  gold: number;
  with_gains: number;
  without_gains: number;
  deaths: number;
  /** Segundos de rival atados, sumando a cada rival. */
  enemy_seconds: number;
  net_gold: number;
  farm_denied: number;
  own_farm_lost: number;
  local_gold: number;
  team_elsewhere: number;
  enemy_elsewhere: number;
  good: number;
  even: number;
  bad: number;
  episodes: PressureEpisode[];
}

/** Rango de Solo/Dúo ahora mismo (league-v4). null si no está clasificado. */
export interface CurrentRank {
  tier: string;
  division: string;
  lp: number;
}

export const getCurrentRank = async (): Promise<CurrentRank | null> => {
  return await invoke<CurrentRank | null>("get_current_rank");
};

export const getPressureSummary = async (): Promise<PressureSummary> => {
  return await invoke<PressureSummary>("get_pressure_summary");
};

/** Una ranked de la TEMPORADA (grabada o no), resumida para la forma reciente. */
export interface SeasonGame {
  riot_match_id: string;
  win: boolean;
  champion: string;
  kills: number;
  deaths: number;
  assists: number;
  game_end_ms: number;
  /** Nota de rendimiento 0–100 dentro del lobby de esa partida. */
  score: number;
}

/** La forma de la cuenta: últimos ranked, rango actual y LP medios por partida. */
export interface SeasonForm {
  games: SeasonGame[];
  tier: string | null;
  division: string | null;
  lp: number | null;
  avg_gain: number | null;
  avg_loss: number | null;
}

export const getSeasonForm = async (): Promise<SeasonForm> => {
  return await invoke<SeasonForm>("get_season_form");
};

/** El carril que peor miras, mirando toda la biblioteca. */
export interface BlindSpot {
  lane: string;
  /** Partidas con datos de miradas. */
  games: number;
  /** En cuantas de ellas ESE carril fue el mas desatendido. */
  games_worst: number;
  avg_gap_secs: number;
  worst_gap_secs: number;
  worst_match_id: string;
}

/** null hasta que haya una partida grabada aqui con miradas. */
export const getBlindSpot = async (): Promise<BlindSpot | null> => {
  return await invoke<BlindSpot | null>("get_blind_spot");
};

/** Una mirada con el carril al que fue. */
export interface CameraLook {
  t: number;
  /** "top" | "mid" | "bot", o null si fue lejos de los tres o no se sabe. */
  lane: string | null;
}

export const getCameraLooks = async (matchId: string): Promise<CameraLook[]> => {
  return await invoke<CameraLook[]>("get_camera_looks", { matchId });
};

/** Cuanto miraste cada carril y cuanto lo tuviste desatendido. */
export interface ZoneStat {
  /** "top", "mid" o "bot". */
  key: string;
  looks: number;
  per_minute: number;
  /** El rato mas largo sin mirar ESE carril. */
  longest_gap_secs: number;
}

/** Vacio en los VODs importados: ahi se sabe que la camara salto, no adonde. */
export const getCameraZones = async (matchId: string): Promise<ZoneStat[]> => {
  return await invoke<ZoneStat[]>("get_camera_zones", { matchId });
};

/** En que punto esta el procesado del video de una partida. */
export type MinimapState = "hecha" | "en_curso" | "falta" | "no_disponible";

export interface MinimapStatus {
  state: MinimapState;
  /** 0-100 de lo ya calculado en pasadas anteriores, si quedo a medias. */
  saved_progress: number | null;
}

export const getMinimapStatus = async (matchId: string): Promise<MinimapStatus> => {
  return await invoke<MinimapStatus>("get_minimap_status", { matchId });
};

/** Para el procesado. Lo calculado se conserva y la siguiente pasada lo retoma. */
export const cancelMatchMinimap = async (matchId: string): Promise<void> => {
  return await invoke<void>("cancel_match_minimap", { matchId });
};

export const getMatchPressure = async (matchId: string): Promise<PressureWindow[]> => {
  return await invoke<PressureWindow[]>("get_match_pressure", { matchId });
};

/**
 * Un episodio de presión segundo a segundo: tu vida (del HUD) y cuántos
 * rivales y aliados tenías encima (del minimapa). Para ver en qué segundo
 * había que soltar.
 */
export interface EpisodeStrip {
  /** "ok", o por qué falta algo: "no_hud" (vida sin leer), "no_minimap"
   *  (rivales sin medir), "no_riot". Con una de las dos fuentes basta para
   *  devolver "ok"; lo que falte llega vacío. */
  status: "ok" | "no_hud" | "no_minimap" | "no_riot";
  /** [t_partida, vida 0..1]. Unas 4 muestras por segundo. Vacío sin HUD. */
  hp: [number, number][];
  /** [t_partida, rivales a ≤1200, aliados a ≤1200 (sin contarte)]. Las
   *  muestras del minimapa (~2 por segundo). Vacío sin minimapa medido. */
  near: [number, number, number][];
  /** Tus muertes dentro del tramo (partida). */
  deaths: number[];
}

/** La franja de un tramo `[from, to]` en segundos de PARTIDA. */
export const getEpisodeStrip = async (matchId: string, from: number, to: number): Promise<EpisodeStrip> =>
  await invoke<EpisodeStrip>("get_episode_strip", { matchId, from, to });

/** Las cuatro series de un jugador, una cifra por fotograma (acumuladas). */
export interface MinuteSeriesPlayer {
  participant_id: number;
  team_id: number;
  champion: string;
  /** "TOP" | "JUNGLE" | "MIDDLE" | "BOTTOM" | "UTILITY" | "". */
  role: string;
  gold: number[];
  xp: number[];
  damage_dealt: number[];
  damage_taken: number[];
}

/** Un objetivo caído y el equipo que se lo llevó. */
export interface MatchObjective {
  /** Segundos de PARTIDA. */
  time: number;
  kind: "dragon" | "elder" | "baron" | "herald" | "grubs" | "atakhan" | "tower" | "inhibitor";
  /** Tipo de dragón ("FIRE_DRAGON"…) o de torre ("OUTER_TURRET"…). */
  detail: string | null;
  /** Carril de la torre o el inhibidor ("TOP_LANE"…). */
  lane: string | null;
  team_id: number;
}

/**
 * Las curvas por minuto de los diez, de `riot_timeline.json`. Sin restar nada:
 * el modo (rival, media rival, equipos, los diez) lo calcula la gráfica.
 */
export interface MinuteSeries {
  status: "ok" | "no_riot";
  /** Minuto de PARTIDA de cada fotograma; el último es el final. */
  minutes: number[];
  /** Los diez, en orden de participantId. */
  players: MinuteSeriesPlayer[];
  objectives: MatchObjective[];
  /** participantId del jugador grabado y de su rival de línea; 0 si no se sabe. */
  self_id: number;
  rival_id: number;
}

export const getMinuteSeries = async (matchId: string): Promise<MinuteSeries> =>
  await invoke<MinuteSeries>("get_minute_series", { matchId });

// Marca o desmarca un suceso como revisado. El estado vive en el JSON de la
// partida, junto a los comentarios: revisar es una tarea con estado y tiene que
// sobrevivir a cerrar la app.
export const setEventReviewed = async (
  matchId: string,
  time: number,
  reviewed: boolean
): Promise<void> => {
  return await invoke<void>("set_event_reviewed", { matchId, time, reviewed });
};

// Marca o desmarca un clip de error como revisado. Vive en el JSON del clip y no
// en el de la partida porque un error marcado no es un suceso de la partida.
export const setErrorClipReviewed = async (
  path: string,
  reviewed: boolean
): Promise<void> => {
  return await invoke<void>("set_error_clip_reviewed", { path, reviewed });
};

// ---------------------------------------------------------------------------
// Baremos de población
// ---------------------------------------------------------------------------

/**
 * Una métrica tuya al lado de la población de tu rango y tu puesto.
 *
 * `percentile` es SIEMPRE el crudo, también donde lo bueno es tener menos: en
 * `deaths_per_game` un 90 significa "mueres más que el 90%". Quien lo pinte
 * tiene que mirar `lower_is_better` e invertirlo (`100 - percentile`) o dibujar
 * el arco al revés. Se dejó así a propósito, para que el signo se vea donde se
 * pinta y no quede escondido en una tabla.
 *
 * `percentile` y `median` vienen a `null` cuando esa métrica no está en el
 * baremo (o el puesto no se conoce): el valor crudo se enseña igualmente.
 */
export interface MetricComparison {
  /** Clave del baremo: "cs_per_min", "kda", "gold_diff_15"… */
  metric: string;
  value: number;
  percentile: number | null;
  median: number | null;
  lower_is_better: boolean;
}

/**
 * Compara una partida contra quienes juegan tu puesto en tu rango.
 *
 * La lista puede venir más corta de las 17 métricas: las que salen del DTO
 * crudo de Riot faltan si esa partida no lo tiene cacheado.
 */
export const getMatchBenchmarks = async (matchId: string): Promise<MetricComparison[]> => {
  return await invoke<MetricComparison[]>("get_match_benchmarks", { matchId });
};

// ---------------------------------------------------------------------------
// Copia de seguridad
// ---------------------------------------------------------------------------

/** Qué hizo una restauración. Ver `import_backup` en el backend. */
export interface ImportReport {
  /** Partidas que ya existían aquí y se les completó algo. */
  restored: number;
  /** Partidas que no existían y se han creado sin vídeo (notas y stats sí). */
  created_without_video: number;
  /** Entradas que no aportaban nada o no se pudieron leer. */
  skipped: number;
}

/**
 * Escribe `Wardline-backup-YYYYMMDD-HHMM.zip` en `destDir` y devuelve la
 * ruta del fichero. Sin vídeos: sólo los JSON (notas, comentarios, momentos
 * revisados, entrenamiento y ajustes SIN la clave de Riot).
 */
/** Vacía el índice de resúmenes (Home, Coach, Patrones): se recalculan al pedirlos. */
export const rebuildIndex = async (): Promise<void> => {
  return await invoke<void>("rebuild_index");
};

export const exportBackup = async (destDir: string): Promise<string> => {
  return await invoke<string>("export_backup", { destDir });
};

/**
 * Restaura una copia. Es aditiva: nunca pisa un dato local que ya tenga
 * contenido, y las partidas cuyo vídeo falta se crean igual (sin `video_path`).
 */
export const importBackup = async (zipPath: string): Promise<ImportReport> => {
  return await invoke<ImportReport>("import_backup", { zipPath });
};

/**
 * Progreso del mantenimiento de la biblioteca al arrancar, evento
 * `library_maintenance`. Se puede ignorar: el trabajo corre igual por detrás.
 */
export interface MaintenanceProgress {
  /** "migration" | "trail" | "camera" | "impact" | "done". */
  phase: string;
  done: number;
  total: number;
}

// ---------------------------------------------------------------------------
// La mano y lo que te comes. Ver `src-tauri/src/hands.rs` y `spells.rs`.
// ---------------------------------------------------------------------------

/** Un sector de la rosa de clics. 0 grados = derecha, 90 = arriba. */
export interface HandSector {
  deg: number;
  clicks: number;
  share: number;
  ring_px: number;
}

/** Un escalon del histograma de distancia, en fraccion de la altura. */
export interface HandRingBin {
  from: number;
  to: number;
  clicks: number;
  share: number;
}

export interface HandTurnGroup {
  clicks: number;
  ring_px_p50: number;
  ring_pct_p50: number;
}

/** Geometria de tus clics de orden en una partida. */
export interface HandReport {
  clicks: number;
  discarded_ui: number;
  left_in_play: number;
  ring_px_p50: number;
  ring_px_p90: number;
  ring_pct_p50: number;
  short_ratio: number;
  sectors: HandSector[];
  rings: HandRingBin[];
  turn_deg_p50: number;
  /** Los clics que cambian de rumbo: ahi viven las esquivas. */
  reactive: HandTurnGroup;
  cruise: HandTurnGroup;
  correction_px_p50: number | null;
  correction_ratio: number;
  angular_cost_deg: number | null;
  angular_cost_reactive_deg: number | null;
  /** 1 = nube donde se espera. Solo penaliza la deriva HORIZONTAL. */
  anchor_conf: number;
  /** Deriva del centroide. La vertical es el HUD y es normal; la lateral no. */
  anchor_dx_px: number;
  anchor_dy_px: number;
  screen_w: number;
  screen_h: number;
  /** Partidas sumadas (versión de historial). 0 = una sola partida. */
  matches?: number;
}

export const getHandReport = async (matchId: string): Promise<HandReport> => {
  return await invoke<HandReport>("get_hand_report", { matchId });
};

/** Las cifras de «Tus clics» de una partida (`clics.rs`). Todo en tiempo vivo. */
export interface ClickStats {
  apm: number | null;
  clicks: number;
  left: number;
  right: number;
  /** Metros de una pantalla de referencia de 1080 px a 96 ppp. */
  traveled_m: number;
  traveled_m_min: number;
  /** Recta entre clics seguidos / camino real del cursor, 0..1. */
  efficiency: number | null;
  spread_px: number | null;
  /** La misma dispersión en píxeles de una pantalla de 1080 de alto. */
  spread_ref: number | null;
  /** Viajes del cursor al borde de la pantalla (paneos con la cámara suelta). */
  edge_pans: number;
  edge_pans_min: number;
  tempo_hz: number | null;
  idle_s: number;
  idle_ratio: number | null;
  alive_s: number;
}

/** Tu mediana de las partidas anteriores (hasta 10). */
export interface ClickBaseline {
  matches: number;
  apm: number | null;
  traveled_m_min: number | null;
  efficiency: number | null;
  spread_ref: number | null;
  tempo_hz: number | null;
  idle_ratio: number | null;
  edge_pans_min: number | null;
}

/** Diez clics seguidos; `start` y `end` en segundos de VÍDEO. */
export interface ClickWindow {
  start: number;
  end: number;
  clicks: number;
  efficiency: number;
  straight_px: number;
  path_px: number;
}

export interface ClickRhythm {
  button: "left" | "right";
  intervals: number;
  hz: number;
  interval_ms: number;
  cv: number;
  /** 100·e^(−CV/50): 100 = metrónomo. */
  consistency: number;
}

export interface ClickPatterns {
  stats: ClickStats;
  baseline: ClickBaseline | null;
  best: ClickWindow[];
  worst: ClickWindow[];
  rhythm: ClickRhythm[];
  /** Tramos vivos en segundos de VÍDEO: lo que se contó. */
  alive: [number, number][];
  deaths_known: boolean;
  screen_w: number;
  screen_h: number;
  /** Minimapa en fracciones de pantalla: x0, x1, y0, y1. */
  minimap: [number, number, number, number];
}

export const getClickPatterns = async (matchId: string): Promise<ClickPatterns> =>
  await invoke<ClickPatterns>("get_click_patterns", { matchId });

/** Tus órdenes de movimiento con la regla de 45° de DOPA Tools (±18° de una
 *  diagonal, medido desde tu campeón en el vídeo). Ver `clics.rs`. */
export interface DopaStats {
  orders: number;
  diagonal: number;
  /** Cambios de rumbo de 60° o más: las esquivas. */
  turns: number;
  turns_diagonal: number;
  /** Dentro del anillo de 400 px (a 1080p). */
  in_ring: number;
  /** Diagonal y dentro del anillo: el modo purista. */
  purist: number;
  /** Rumbos en sectores de 10°, desde 0° = derecha, antihorario. */
  sectors: number[];
}

export interface ClickGame {
  id: string;
  date: string;
  champion: string;
  result: string;
  stats: ClickStats;
  dopa: DopaStats | null;
  /** Se puede leer el vídeo para tener la comparación con DOPA. */
  can_read: boolean;
}

export interface ClickCareer {
  /** De la más nueva a la más vieja. */
  games: ClickGame[];
  /** Tu mediana de las 10 más nuevas. */
  median: ClickBaseline | null;
  dopa: DopaStats;
  dopa_games: number;
}

export const getClickCareer = async (): Promise<ClickCareer> => await invoke<ClickCareer>("get_click_career");

/** Un hechizo que te comes, agregado. */
export interface SpellHit {
  spell: string;
  /** 1=Q, 2=W, 3=E, 4=R. 0 en pasivas, objetos e invocador. */
  slot: number;
  basic: boolean;
  champion: string;
  /** La unidad que pego: distinta del campeon en mascotas. */
  unit: string;
  times: number;
  deaths: number;
  damage: number;
  damage_avg: number;
  share: number;
  still_deaths: number;
  /** De esas muertes, en cuantas ibas en linea recta (giro < 45 grados). */
  straight_deaths: number;
  last_order_secs_p50: number | null;
}

export interface HandWindow {
  orders: number;
  last_order_secs: number;
  ring_px_p50: number;
  max_turn_deg: number;
  /** Siempre falso en quien clica sin parar; el que discrimina es `straight`. */
  still: boolean;
  /** El rumbo nunca cambio 45 grados: moriste sin intentar esquivar. */
  straight: boolean;
}

export interface TopSpell {
  spell: string;
  slot: number;
  basic: boolean;
  champion: string;
  damage: number;
}

export interface DeathAutopsy {
  t_game: number;
  t_video: number;
  killer: string;
  damage_champions: number;
  damage_other: number;
  top: TopSpell[];
  hand: HandWindow | null;
}

export interface SpellReport {
  matches: number;
  deaths: number;
  still_deaths: number;
  straight_deaths: number;
  deaths_with_hand: number;
  damage_champions: number;
  damage_other: number;
  damage_teamfight: number;
  spells: SpellHit[];
  autopsies: DeathAutopsy[];
}

/** Lo que te comiste en ESTA partida. Necesita la timeline ya descargada. */
export const getSpellAutopsy = async (matchId: string): Promise<SpellReport> => {
  return await invoke<SpellReport>("get_spell_autopsy", { matchId });
};

/** Lo mismo sobre todo el historial ya sincronizado. No gasta cuota de API. */
/** Lo que te puso un golpe, si su icono se reconoció en la fila de efectos. */
export interface HitEffect {
  champion: string;
  /** "Q", "W", "E", "R", "P" o el invocador ("Ignite"); null si no se sabe. */
  ability: string | null;
  icon: string;
}

/** Una pelea que te empezó un rival (ver `golpes.rs`). */
export interface HitOpener {
  t_game: number;
  t_video: number;
  hit_pct: number;
  hit_hp: number | null;
  hp_before_pct: number;
  fight_pct: number;
  fight_hits: number;
  enemies_near: number;
  from_fog: boolean;
  straight: boolean | null;
  reaction: { key: string; secs: number } | null;
  effect: HitEffect | null;
  died: boolean;
  /** Hacia dónde te movías respecto al rival más cercano en pantalla. */
  line: "lateral" | "away" | "toward" | "offscreen" | null;
}

export interface HitsReport {
  /** "ok", "no_hud", "reading", "hud_unreadable", "no_minimap" o "no_riot". */
  status: string;
  matches: number;
  hits: number;
  openers: number;
  straight: number;
  straight_known: number;
  from_fog: number;
  died: number;
  matches_with_keys: number;
  reaction_known: number;
  reaction_n: number;
  reaction_p50: number | null;
  /** Aperturas con la línea de fuego medida (denominador de las tres siguientes). */
  line_known: number;
  line_lateral: number;
  line_away: number;
  line_toward: number;
  line_offscreen: number;
  effects: { effect: HitEffect; times: number; icon_url: string | null }[];
  list: HitOpener[];
}

export const getHitsTaken = async (matchId: string): Promise<HitsReport> =>
  await invoke<HitsReport>("get_hits_taken", { matchId });

export const getHitsTakenCareer = async (): Promise<HitsReport> =>
  await invoke<HitsReport>("get_hits_taken_career");

/** Dónde estaba el choque de oleadas de un carril: 0 = tu base, 1 = la suya. */
export interface LanePush {
  lane: "top" | "mid" | "bot";
  push: number | null;
}

export interface WavesReport {
  /** "ok", "no_waves", "reading", "unreadable" o "no_riot". */
  status: string;
  matches: number;
  /** `[t_partida, top, mid, bot]`, -1 donde no se vio oleada. */
  series: [number, number, number, number][];
  invades: { t_game: number; t_video: number; camp: string; lanes: LanePush[]; verdict: "prio" | "half" | "none" | "early" | "unknown"; died: boolean }[];
  ganks: GankWaves[];
  objectives: { t_game: number; t_video: number; kind: string; ours: boolean; lanes: LanePush[]; verdict: "prio" | "half" | "none" | "unknown" }[];
}

/** Zona de la teoría del gank (`zonas.rs`): 3 | 2 | 1 | 2 | 3 de tu torre exterior a la suya. */
export type GankZone = "own_3" | "own_2" | "center_1" | "enemy_2" | "enemy_3";

export interface GankWaves {
  t_game: number;
  t_video: number;
  lane: "top" | "mid" | "bot";
  push: number | null;
  setup: "good" | "even" | "dive" | "unknown";
  outcome: "success" | "neutral" | "failed";
  /** Cuando pisaste la línea (rastro del vídeo), o `t_game` si no se te vio entrar. */
  t_start: number;
  start_from_video: boolean;
  /** Zona de la oleada al empezar. */
  zone: GankZone | null;
  /** Oleada en tu 2 (sólo top y bot; en mid la teoría no marca mejor lado). */
  best_side: boolean | null;
  entry: "own_jungle" | "river" | "enemy_jungle" | "mid" | "base" | null;
  entry_region: string | null;
  /** Zona del rival en el fotograma de la API más cercano (≤ 20 s). */
  rival_zone: GankZone | null;
  /** Tu nivel menos el del rival. */
  level_diff: number | null;
  /** Nivel de tu compañero de su puesto menos el suyo. */
  lane_level_diff: number | null;
  /** R aprendida al empezar (`SKILL_LEVEL_UP`), tuya y suya. */
  has_r: boolean;
  rival_has_r: boolean | null;
  /** 0..1, sólo con un fotograma de la API a ≤ 15 s. */
  rival_hp: number | null;
}

/** Oleadas y macro de una partida (las lee del vídeo si faltan: segundos). */
export const getWaves = async (matchId: string): Promise<WavesReport> =>
  await invoke<WavesReport>("get_waves", { matchId });

export const getWavesCareer = async (): Promise<WavesReport> =>
  await invoke<WavesReport>("get_waves_career");

export interface AimBucket {
  key: string;
  n: number;
  known: number;
  hits: number;
}

/** Puntería (ver `barras.rs`): sólo en partidas con las teclas grabadas. */
export interface AimReport {
  /** "ok", "no_keys", "no_bars" o "no_match". */
  status: string;
  matches: number;
  presses: number;
  aimed: number;
  by_aim: AimBucket[];
  by_key: AimBucket[];
  list: { t_video: number; key: string; aim: "direct" | "lead" | "behind" | "still"; offset_deg: number; hit: boolean | null }[];
}

export const getAim = async (matchId: string): Promise<AimReport> =>
  await invoke<AimReport>("get_aim", { matchId });

/** Lee el HUD de una partida (vida y efectos). El avance llega por `hud_progress`. */
export const readMatchHud = async (matchId: string): Promise<void> =>
  await invoke<void>("read_match_hud", { matchId });

export const getSpellDiet = async (): Promise<SpellReport> => {
  return await invoke<SpellReport>("get_spell_diet");
};

// ------------------------------------------------------------ ruta de jungla
// Ver `src-tauri/src/jungle_route.rs`. Todos los tiempos en segundos de
// PARTIDA; para saltar al vídeo se suma `video_offset`.

export interface CampClear {
  /** "blue" | "gromp" | "wolves" | "raptors" | "red" | "krugs" | "scuttle_top" | "scuttle_bot" */
  camp: string;
  side: "own" | "enemy" | "river";
  start: number;
  end: number;
}

export interface JungleTimeBudget {
  farming: number;
  moving: number;
  lane: number;
  base: number;
  dead: number;
  unknown: number;
}

export interface JungleDeath {
  time: number;
  /** "farming" | "invading" | "scuttle" | "lane" | "river" | "own_jungle" | "enemy_jungle" | "base" */
  activity: string;
  camp: string | null;
}

export interface JungleRoute {
  video_offset: number;
  game_duration: number;
  clears: CampClear[];
  first_clear_camps: number;
  first_clear_end: number | null;
  full_clear: boolean;
  recalls: number[];
  budget: JungleTimeBudget;
  invades: number;
  scuttles: number;
  mean_delay: number | null;
  delays: number;
  deaths: JungleDeath[];
  coverage: number;
  /** De los minutos con súbditos de jungla según la API, en cuántos vio un campamento el rastro. */
  agreement: number;
}

export interface JungleRouteResponse {
  status: "ok" | "not_jungle" | "no_minimap" | "no_riot" | "no_track";
  route: JungleRoute | null;
}

export interface JungleRouteGame {
  match_id: string;
  date: string;
  champion: string;
  result: string;
  route: JungleRoute;
}

/** Por debajo de esto la ruta se marca como dudosa. Igual que `ACUERDO_MIN` en Rust. */
export const JUNGLE_AGREEMENT_MIN = 0.6;

export const getJungleRoute = async (matchId: string): Promise<JungleRouteResponse> =>
  await invoke<JungleRouteResponse>("get_jungle_route", { matchId });

/** Un clear récord de la hoja comunitaria de clears de jungla (jungle_records.rs). */
export interface RecordClear {
  /** Como lo escribe la hoja: "Kha'Zix". */
  champion: string;
  /** "26.16", "26.01PBE"… */
  patch: string;
  /** Tiempo de juego al acabar el último campamento. */
  clearS: number;
  camps: number;
  smites: number;
  /** Claves de jungle_route.rs ("raptors", "red"…) más "recall" y "scuttle". */
  route: string[];
  videoUrl: string;
  /** Solo si el vídeo es de YouTube. */
  youtubeId: string | null;
  startS: number;
  player: string;
  /** Runas y build abreviadas: "QEQ, AD/AD/HPS". */
  notes: string;
  category: "meta" | "off_meta" | "non_meta" | "outdated";
}

export interface JungleRecords {
  /** Clears completos del campeón, del parche de la partida o anteriores; el más rápido primero. */
  records: RecordClear[];
  /** La hoja tiene clears de ese campeón aunque ninguno valga (parche posterior, incompletos). */
  anyForChampion: boolean;
  /** "S16/2026". */
  season: string | null;
  /** Epoch ms de la copia local. */
  updatedMs: number | null;
  sheetUrl: string;
  /** No hay copia y no se pudo bajar. */
  unavailable: boolean;
}

/** La hoja comunitaria entera, para la pantalla Clears. */
export interface JungleClearCatalog {
  /** Todos los clears (también los de 3 campamentos): la pantalla filtra. */
  records: RecordClear[];
  season: string | null;
  updatedMs: number | null;
  sheetUrl: string;
  unavailable: boolean;
}

export const getJungleClearCatalog = async (): Promise<JungleClearCatalog> =>
  await invoke<JungleClearCatalog>("get_jungle_clear_catalog");

/** Récords de primer clear de un campeón hasta un parche ("16.21"). */
export const getJungleRecords = async (champion: string, patch: string | null): Promise<JungleRecords> =>
  await invoke<JungleRecords>("get_jungle_records", { champion, patch });

export const getJungleRoutes = async (): Promise<JungleRouteGame[]> =>
  await invoke<JungleRouteGame[]>("get_jungle_routes");

// ------------------------------------------------------------ oro en directo
// Ver `src-tauri/src/gold.rs`. Tiempos en segundos de PARTIDA.

export interface GoldIncome {
  passive: number;
  camps: number;
  farm: number;
  takedowns: number;
  objectives: number;
  other: number;
}

export interface GoldReport {
  income: GoldIncome;
  recalls: { time: number; gold: number; spent: number }[];
  deaths: { time: number; unspent: number }[];
  video_offset: number;
  samples: number;
}

export interface GoldResponse {
  status: "ok" | "no_series" | "no_riot";
  report: GoldReport | null;
}

export const getGoldReport = async (matchId: string): Promise<GoldResponse> =>
  await invoke<GoldResponse>("get_gold_report", { matchId });

/** Tu mano sobre tus últimas partidas (ver `hands::get_hand_career`). */
export const getHandCareer = async (): Promise<HandReport> => await invoke<HandReport>("get_hand_career");

// ------------------------------------------------------------ recorrido
// Ver `src-tauri/src/track.rs`. Tiempos en segundos de PARTIDA; coordenadas de
// juego (0..14870, y hacia arriba).

export interface TrackOthers {
  t: number;
  /** Aliados [x, y]. */
  a: [number, number][];
  /** Rivales a la vista [x, y]. */
  e: [number, number][];
}

export interface MatchTrack {
  video_offset: number;
  duration: number;
  champion: string;
  /** Tu rastro: [t, x, y]. */
  me: [number, number, number][];
  others: TrackOthers[];
  clears: CampClear[];
  deaths: { t: number; x: number; y: number }[];
  recalls: number[];
  /** Recorte del minimapa en el vídeo, [x0, x1, y0, y1] en fracciones: el
   *  mismo con el que se midió el rastro. Sin él, el recorte fijo. */
  minimap_rect?: [number, number, number, number];
}

export interface MatchTrackResponse {
  status: "ok" | "no_minimap" | "no_riot" | "no_track";
  track: MatchTrack | null;
}

export const getMatchTrack = async (matchId: string): Promise<MatchTrackResponse> =>
  await invoke<MatchTrackResponse>("get_match_track", { matchId });

/** Genera un MP4 del minimapa de la grabación con tu estela, acelerado
 *  `speed` veces, entre dos segundos de PARTIDA. Devuelve la ruta. Progreso
 *  en el evento `route_export_progress` (`[matchId, 0..100]`). */
export const exportRouteVideo = async (
  matchId: string,
  speed: number,
  from: number,
  to: number,
  trail: "off" | "recent" | "sofar"
): Promise<string> => await invoke<string>("export_route_video", { matchId, speed, from, to, trail });
