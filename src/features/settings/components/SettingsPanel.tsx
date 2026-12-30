import React, { useState, useEffect, useRef } from "react";
import { useLocation } from "react-router-dom";
import { getRecorderStatus, startManualRecording, stopManualRecording, getAudioStatus, getVideoSettings, setVideoSettings, getAppConfig, setAppConfig, getUiScale, checkRiotKey, getDiskUsage, previewStorageLimits, getHotkeys, setHotkeys, exportBackup, importBackup, rebuildIndex, getMinimapDetection, getLcuStatus, AppConfig, type DiskSpaceInfo, type HotkeyConfig, type HudSettings, type LcuStatus, type MaintenanceProgress } from "../../../core/tauri-ipc";
import { formatDecimal, withPercent } from "../../../core/benchmarkFormat";
import { queueKey } from "../../../core/matchStats";
// La lista de regiones se comparte con el asistente de primer arranque.
import { RIOT_PLATFORMS, platformLabel } from "../../../core/riotRegions";
import { AudioStatus, VideoSettings } from "../../../types";
import { Archive, CircleAlert, CircleCheck, CircleDashed, Download, Eye, EyeOff, FolderOpen, Play, RefreshCw, RotateCcw, Upload, Wand2, X } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { RIOT_DEV_PORTAL } from "../../../components/RiotKeyBanner";
import { useDialog } from "../../../components/ui/DialogProvider";
import { Button } from "../../../components/ui/Button";
import { Segmented } from "../../../components/ui/Segmented";
import { useToast } from "../../../components/ui/Toaster";
import { listen } from "@tauri-apps/api/event";
import { useOnboarding } from "../../onboarding/useOnboarding";
import { useAppStore } from "../../../store/useAppStore";
import { DiskMeter } from "./DiskMeter";
import { HotkeyCapture } from "./HotkeyCapture";
import { getVersion } from "@tauri-apps/api/app";
import { checkForUpdateNow, esPorPartidaEnCurso, getPendingUpdate, installPendingUpdate, onUpdateProgress, onUpdateReady, type PendingUpdate } from "../../../core/updates";
import { useLang } from "../../../core/LanguageProvider";
import { LANGUAGES, type Language } from "../../../core/i18n";
import { THEMES, useTheme, type Theme } from "../../../core/ThemeProvider";
import { Select } from "../../../components/ui/Select";
import { ScreenTitle } from "../../../components/ScreenTitle";
import "./SettingsPanel.css";

// Mismos límites que aplica el backend (`storage::MIN_STORAGE_GB` y el clamp de
// `set_app_config`). Los dos campos gobiernan borrados de ficheros, así que un 0
// colado por un campo vacío significaría "vacía la biblioteca".
const MIN_STORAGE_GB = 10;
const MAX_STORAGE_GB = 100_000;
const MAX_PRUNE_DAYS = 3650;

/** Los mismos valores de fábrica que el backend (`VideoSettings::default`). */
const VIDEO_DEFAULTS: Required<Pick<VideoSettings, "fps" | "quality">> & {
  resolution: NonNullable<VideoSettings["resolution"]>;
} = { fps: 60, quality: "High", resolution: "native" };

/** Y los de almacenamiento (`AppConfig::default`). La carpeta NO se toca. */
const STORAGE_DEFAULTS = { max_storage_gb: 100, auto_prune_days: 0 };

/** Nombre técnico del codificador: igual en todos los idiomas. */
const ENCODER_LABEL = "NVENC · GPU";

/** Duración de la prueba rápida de grabación, en segundos. */
const QUICK_TEST_SECONDS = 10;

const clampStorageGb = (raw: string): number => {
  const n = Math.round(Number(raw));
  if (!Number.isFinite(n)) return MIN_STORAGE_GB;
  return Math.min(Math.max(n, MIN_STORAGE_GB), MAX_STORAGE_GB);
};

const clampPruneDays = (raw: string): number => {
  const n = Math.round(Number(raw));
  if (!Number.isFinite(n)) return 0;
  return Math.min(Math.max(n, 0), MAX_PRUNE_DAYS);
};

/** Máximo de `MinimapScale`: el deslizador de League va de 0 a 3. Misma cota
 *  que el backend (`camera_input::ESCALA_MAX`). */
const MAX_MINIMAP_SCALE = 3;

/** La escala forzada del minimapa: vacío (o basura) = automático, `null`. */
const parseMinimapOverride = (raw: string): number | null => {
  if (raw.trim() === "") return null;
  const n = Number(raw.replace(",", "."));
  if (!Number.isFinite(n)) return null;
  return Math.round(Math.min(Math.max(n, 0), MAX_MINIMAP_SCALE) * 100) / 100;
};

/* -------------------------------------------------------------- categorías
   Seis. La activa vive en estado y se recuerda en localStorage; además se
   puede pedir por la URL con `?cat=account` (HashRouter: `#/settings?cat=account`),
   que es como debería llegar quien viene a "arreglar la clave" desde el rail o
   desde Hoy. Los alias existen para que el enlace no dependa del nombre interno.
   «Apariencia» (tema e idioma) se separó de «Cuenta y Riot»: no tienen nada
   que ver con Riot y quien los buscaba no los encontraba ahí. */
type Category = "recording" | "storage" | "account" | "appearance" | "advanced" | "diagnostics";

const CATEGORIES: { key: Category; label: string }[] = [
  // "Recording" ya está traducida como "Grabando" (estado del grabador), así que
  // la categoría necesita su propia clave.
  { key: "recording", label: "Capture" },
  { key: "storage", label: "Storage" },
  { key: "account", label: "Account and Riot" },
  { key: "appearance", label: "Appearance" },
  { key: "advanced", label: "Advanced" },
  { key: "diagnostics", label: "Diagnostics" },
];

const CATEGORY_ALIASES: Record<string, Category> = {
  recording: "recording",
  capture: "recording",
  video: "recording",
  storage: "storage",
  backup: "storage",
  account: "account",
  riot: "account",
  key: "account",
  appearance: "appearance",
  theme: "appearance",
  language: "appearance",
  lang: "appearance",
  advanced: "advanced",
  updates: "advanced",
  diagnostics: "diagnostics",
  tools: "diagnostics",
};

/** El tema en el orden de Figma: el claro primero, que es el que se usa. */
const THEME_ORDER: Theme[] = ["light", "dark", "system"];
/** Tamaños de la interfaz; 0 es automático, según la pantalla. */
const UI_SCALES = [0, 1, 1.15, 1.25, 1.5];

const CATEGORY_STORAGE_KEY = "settingsCategory";

const categoryFromSearch = (search: string): Category | null => {
  const raw = new URLSearchParams(search).get("cat");
  return raw ? CATEGORY_ALIASES[raw.toLowerCase()] ?? null : null;
};

const readStoredCategory = (): Category | null => {
  try {
    const raw = localStorage.getItem(CATEGORY_STORAGE_KEY);
    return raw && raw in CATEGORY_ALIASES ? CATEGORY_ALIASES[raw] : null;
  } catch {
    return null;
  }
};

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

/**
 * Fase de gameflow del cliente de League → clave de i18n. Una fase que no está
 * aquí (Riot añade alguna de vez en cuando) se enseña tal cual la da el cliente.
 */
const LCU_PHASES: Record<string, string> = {
  None: "In the client",
  Lobby: "In a lobby",
  Matchmaking: "In queue",
  CheckedIntoTournament: "Checked into Clash",
  ReadyCheck: "Match found",
  ChampSelect: "Champion select",
  GameStart: "Loading the game",
  InProgress: "In game",
  Reconnect: "Reconnecting",
  WaitingForStats: "Waiting for stats",
  PreEndOfGame: "Post-game",
  EndOfGame: "Post-game",
  TerminatedInError: "Game ended with an error",
};

/**
 * Fila de ajuste: título y ayuda a la izquierda, control a la derecha.
 *
 * Fuera del panel a propósito: definida dentro del render era un componente
 * nuevo en cada pintado, y React remontaba sus hijos (los campos perdían el
 * foco a cada tecla).
 */
const Row: React.FC<{
  label: string;
  desc?: string;
  /** Deja que los controles bajen de línea. Para las filas con varios. */
  wrap?: boolean;
  children: React.ReactNode;
}> = ({ label, desc, wrap, children }) => (
  <div className={wrap ? "stg-row stg-row--wrap" : "stg-row"}>
    <div className="stg-row__txt">
      <h2 className="stg-row__title">{label}</h2>
      {desc && <p className="stg-row__help">{desc}</p>}
    </div>
    <div className="stg-row__ctl">{children}</div>
  </div>
);

/**
 * Estado de una pieza de la cadena de captura. Bien y mal llevan icono (no
 * solo color: con un punto verde o rojo, el daltónico no distinguía uno de
 * otro); «apagado» no es un fallo (el cliente de League cerrado) y va en
 * --faint; «grabando» es el punto rojo que late, como en toda la app.
 */
type DiagTone = "ok" | "bad" | "off" | "rec";

const DiagIcon: React.FC<{ tone: DiagTone }> = ({ tone }) =>
  tone === "rec" ? (
    <span className="stg-dot" aria-hidden="true" />
  ) : tone === "ok" ? (
    <CircleCheck size={16} className="stg-ico" data-tone="ok" aria-hidden="true" />
  ) : tone === "bad" ? (
    <CircleAlert size={16} className="stg-ico" data-tone="bad" aria-hidden="true" />
  ) : (
    <CircleDashed size={16} className="stg-ico" aria-hidden="true" />
  );

/**
 * Tira de diagnóstico: lo primero de Grabación y de Diagnóstico. El estado no
 * se ajusta, se comprueba, así que va arriba y con la ÚNICA acción oro de la
 * pantalla (la prueba de 10 segundos). La nota de debajo dice qué está
 * haciendo la prueba o el mantenimiento de la biblioteca.
 */
const DiagStrip: React.FC<{
  label: string;
  cells: { label: string; tone: DiagTone; value: React.ReactNode; title?: string }[];
  action: React.ReactNode;
  note?: React.ReactNode;
}> = ({ label, cells, action, note }) => (
  <section className="card stg-diag" aria-label={label}>
    {cells.map((c) => (
      <div className="stg-diag__c" key={c.label}>
        <span className="u-label">{c.label}</span>
        <span className="stg-diag__v" title={c.title}>
          <DiagIcon tone={c.tone} />
          <span>{c.value}</span>
        </span>
      </div>
    ))}
    <div className="stg-diag__act">{action}</div>
    {note && <p className="u-meta stg-diag__note" role="status">{note}</p>}
  </section>
);

export const SettingsPanel: React.FC = () => {
  const location = useLocation();
  const [category, setCategoryState] = useState<Category>(
    () => categoryFromSearch(location.search) ?? readStoredCategory() ?? "recording"
  );
  const setCategory = (c: Category) => {
    setCategoryState(c);
    try {
      localStorage.setItem(CATEGORY_STORAGE_KEY, c);
    } catch {
      /* sin localStorage no se recuerda, y ya */
    }
  };
  // Si alguien navega a `/settings?cat=…` con el panel ya montado (los paneles
  // se quedan montados), hay que obedecer igual.
  useEffect(() => {
    const c = categoryFromSearch(location.search);
    if (c) setCategory(c);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [location.search]);
  // La página entera hace scroll (la sub-navegación se queda pegada arriba):
  // al cambiar de categoría se vuelve al principio, o la nueva empezaría a
  // media altura.
  const scrollRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    scrollRef.current?.scrollTo({ top: 0 });
  }, [category]);

  const [isRecording, setIsRecording] = useState<boolean>(false);
  // null hasta que el backend contesta al menos una vez: la celda del grabador
  // no puede decir "en espera" sin haberlo preguntado.
  const [recorderKnown, setRecorderKnown] = useState<boolean>(false);
  const [manualId, setManualId] = useState<string>("");
  const [statusMsg, setStatusMsg] = useState<string>("");
  const [isProcessing, setIsProcessing] = useState<boolean>(false);
  // Segundos que quedan de la prueba rápida; null = no hay prueba en curso.
  const [testLeft, setTestLeft] = useState<number | null>(null);
  const [audio, setAudio] = useState<AudioStatus | null>(null);
  const [audioLoading, setAudioLoading] = useState<boolean>(false);
  const [video, setVideo] = useState<VideoSettings>({ fps: 60, quality: "High" });
  // Atajos globales. Viven en su propio fichero, no en la config de la app.
  const [hotkeys, setHotkeysState] = useState<HotkeyConfig | null>(null);
  // null = todavía no ha llegado del backend. Antes había aquí una config
  // inventada (100 GB, español apagado…) que se pintaba medio segundo y luego
  // saltaba a la de verdad: el usuario veía valores que no eran los suyos.
  const [config, setConfig] = useState<AppConfig | null>(null);
  // Los dos campos numéricos se editan como texto: si se guardara el `Number()` de
  // cada pulsación, vaciar el campo enviaría un 0 al backend. Se acotan al salir.
  const [storageDraft, setStorageDraft] = useState<string>("");
  const [pruneDraft, setPruneDraft] = useState<string>("");
  const [minimapDraft, setMinimapDraft] = useState<string>("");
  // Lo que se lee ahora de los ajustes de League. `undefined` = aún preguntando.
  const [minimapHud, setMinimapHud] = useState<HudSettings | null | undefined>(undefined);
  const [proxyDraft, setProxyDraft] = useState<string>("");
  // La clave se enseña tapada; el ojo es para comprobar que se pegó entera.
  const [showKey, setShowKey] = useState<boolean>(false);
  // El disco es lo primero que se mira al entrar aqui y no se estaba pidiendo:
  // la cuota se ajustaba a ciegas, sin saber cuanto se lleva usado.
  // Trae también el hueco REAL del volumen: la cuota sola mentía (un disco lleno
  // se leía como "20% usado" mientras la grabadora ya se negaba a grabar).
  const [disk, setDisk] = useState<DiskSpaceInfo | null>(null);
  const [updateMsg, setUpdateMsg] = useState<string>("");
  const [isUpdating, setIsUpdating] = useState<boolean>(false);
  const [isDownloading, setIsDownloading] = useState<boolean>(false);
  const [downloadProgress, setDownloadProgress] = useState<number>(0);
  // El instalador corre en silencio y la app se cierra sola para poder
  // reemplazar su .exe: sin este velo son unos segundos en negro que parecen
  // un cuelgue.
  const [isInstalling, setIsInstalling] = useState<boolean>(false);
  const [appVersion, setAppVersion] = useState<string>("");
  // "Al día" solo se puede decir tras preguntar: el backend comprueba solo al
  // arrancar, pero no avisa cuando NO encuentra nada. Hasta que se pulse
  // "Buscar actualizaciones" en esta sesión, solo se sabe la versión.
  const [upToDate, setUpToDate] = useState<boolean>(false);
  // Lo que el backend ya ha bajado por su cuenta y espera a que digas cuándo.
  const [pending, setPending] = useState<PendingUpdate | null>(null);
  const { showError, showConfirm } = useDialog();
  const { toast } = useToast();
  const { lang, setLang, t } = useLang();
  const { theme, setTheme } = useTheme();
  // Lo que daría «Automático» en esta pantalla, para ponerle el número.
  const [uiScaleAuto, setUiScaleAuto] = useState<number | null>(null);
  useEffect(() => {
    getUiScale().then((e) => setUiScaleAuto(e.auto)).catch(() => {});
  }, []);
  // El asistente de primer arranque, para poder volver a lanzarlo desde aquí.
  const { restart: restartOnboarding } = useOnboarding();
  // Copia de seguridad: se deshabilitan los botones mientras el zip se escribe
  // o se lee, que puede tardar unos segundos con la biblioteca llena.
  const [backupBusy, setBackupBusy] = useState<"export" | "import" | "index" | null>(null);
  /**
   * Mantenimiento de la biblioteca al arrancar (evento `library_maintenance`).
   *
   * Es trabajo que corre solo por detrás y se puede ignorar; se enseña en voz
   * baja porque explica por qué la app va lenta el primer minuto tras
   * actualizar, no porque haya que hacer nada.
   */
  const [maint, setMaint] = useState<MaintenanceProgress | null>(null);
  // Cliente de League (LCU): null hasta la primera respuesta del backend.
  const [lcu, setLcu] = useState<LcuStatus | null>(null);
  useEffect(() => {
    getLcuStatus().then(setLcu).catch(() => {});
    const stop = listen<LcuStatus>("lcu-status", (e) => setLcu(e.payload));
    return () => {
      stop.then((f) => f()).catch(() => {});
    };
  }, []);
  // Para que la cuenta atrás de la prueba no escriba en un panel ya muerto.
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => { alive.current = false; };
  }, []);

  const checkStatus = async () => {
    try {
      const status = await getRecorderStatus();
      setIsRecording(status);
      setRecorderKnown(true);
    } catch (err) {
      console.error(err);
      setRecorderKnown(false);
    }
  };

  const refreshAudio = async () => {
    setAudioLoading(true);
    try {
      setAudio(await getAudioStatus());
    } catch (err) {
      console.error(err);
    } finally {
      setAudioLoading(false);
    }
  };

  const saveVideo = async (
    fps: number,
    quality: string,
    resolution?: VideoSettings["resolution"]
  ) => {
    try {
      setVideo(await setVideoSettings(fps, quality, resolution));
    } catch (err) {
      console.error(err);
      showError(t("Error: {msg}", { msg: String(err) }));
    }
  };

  /** Refresca el disco. Se llama al entrar y tras cambiar cuota o carpeta. */
  const refreshDisk = () => {
    getDiskUsage().then(setDisk).catch(() => {});
  };

  useEffect(() => {
    checkStatus();
    refreshAudio();
    getVideoSettings().then(setVideo).catch(console.error);
    refreshDisk();
    getHotkeys().then(setHotkeysState).catch(console.error);
    getVersion().then(setAppVersion).catch(console.error);
    getMinimapDetection()
      .then((d) => setMinimapHud(d.hud))
      .catch(() => setMinimapHud(null));
    getPendingUpdate().then(setPending).catch(() => {});
    getAppConfig()
      .then(c => {
        setConfig(c);
        setStorageDraft(String(c.max_storage_gb));
        setPruneDraft(String(c.auto_prune_days));
        setMinimapDraft(c.minimap_scale_override == null ? "" : String(c.minimap_scale_override));
        setProxyDraft(c.riot_proxy_url ?? "");
      })
      .catch(console.error);
    // La descarga la arranca el backend por su cuenta: si ocurre mientras estás
    // mirando esta pantalla, la barra se mueve sin que hayas pulsado nada.
    const stopProgress = onUpdateProgress(({ percent }) => {
      setIsDownloading(percent < 100);
      setDownloadProgress(percent);
      setUpdateMsg(`${t("Downloading…")} ${withPercent(percent)}`);
    });
    const stopReady = onUpdateReady((u) => {
      setIsDownloading(false);
      setUpdateMsg("");
      setPending(u);
    });
    const interval = setInterval(checkStatus, 2000);
    return () => {
      clearInterval(interval);
      stopProgress.then((f) => f()).catch(() => {});
      stopReady.then((f) => f()).catch(() => {});
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Estado de la clave de Riot: null = sin comprobar. Existe porque una clave
  // que no se guarda o que no sirve era invisible hasta que fallaba algo mucho
  // despues, con un error que no la señalaba.
  const [keyState, setKeyState] = useState<"saving" | "ok" | "bad" | null>(null);
  const [keyMsg, setKeyMsg] = useState<string>("");

  /**
   * Guarda SOLO lo que se le pasa. El backend recibe un parche, así que ya no
   * hace falta reenviar la config entera — que es como se perdían campos: quien
   * olvidaba uno lo reseteaba sin enterarse.
   */
  const handleSaveConfig = async (patch: Partial<AppConfig>) => {
    setConfig((prev) => (prev ? { ...prev, ...patch } : prev));
    try {
      await setAppConfig(patch);
    } catch (e) {
      // Antes esto era un console.error: el fallo no salia de la consola. Y el
      // backend, encima, se tragaba los errores de escritura y decía que sí.
      showError(t("Error: {msg}", { msg: String(e) }));
      throw e;
    }
  };

  /**
   * Guarda el atajo. El backend es quien decide si la tecla vale: si no la sabe
   * registrar, rechaza y el mensaje sube tal cual al botón de captura.
   */
  const handleSaveHotkey = async (replay: string) => {
    setHotkeysState(await setHotkeys(replay));
  };

  /** Vuelve el vídeo a fábrica: 60 FPS, calidad alta y resolución nativa. */
  const handleResetVideo = async () => {
    const ok = await showConfirm({
      title: t("Reset to defaults"),
      message: t("Video goes back to 60 FPS, High quality and Native resolution."),
      confirmText: t("Reset"),
    });
    if (!ok) return;
    await saveVideo(VIDEO_DEFAULTS.fps, VIDEO_DEFAULTS.quality, VIDEO_DEFAULTS.resolution);
  };

  /**
   * Y el almacenamiento. La carpeta se queda como está a propósito: moverla no
   * es un ajuste que se pueda deshacer solo, porque los vídeos no viajan con
   * ella.
   */
  const handleResetStorage = async () => {
    const ok = await showConfirm({
      title: t("Reset to defaults"),
      message: t("Storage quota goes back to {n} GB and auto-prune is turned off. Your save location is not touched.", { n: STORAGE_DEFAULTS.max_storage_gb }),
      confirmText: t("Reset"),
    });
    if (!ok) return;
    await guardarLimites(STORAGE_DEFAULTS);
  };

  /**
   * Guarda la cuota y la antigüedad. Bajarlas borra vídeos en la siguiente
   * pasada de limpieza, sin más aviso y sin papelera: si se va a llevar alguno,
   * se dice cuántos y cuánto pesan antes de guardar. Si no, no se pregunta.
   */
  const guardarLimites = async (patch: Partial<typeof STORAGE_DEFAULTS>) => {
    if (!config) return;
    const antes = { max_storage_gb: config.max_storage_gb, auto_prune_days: config.auto_prune_days };
    const nuevo = { ...antes, ...patch };
    const pintar = (v: typeof antes) => {
      setStorageDraft(String(v.max_storage_gb));
      setPruneDraft(String(v.auto_prune_days));
    };
    pintar(nuevo);
    const aprieta =
      nuevo.max_storage_gb < antes.max_storage_gb ||
      (nuevo.auto_prune_days > 0 && (antes.auto_prune_days === 0 || nuevo.auto_prune_days < antes.auto_prune_days));
    try {
      if (aprieta) {
        const { videos, bytes } = await previewStorageLimits(nuevo.max_storage_gb, nuevo.auto_prune_days);
        if (videos > 0) {
          const vars = { n: videos, size: formatDecimal(bytes / 1024 ** 3, 1) };
          const ok = await showConfirm({
            title: t("This will delete videos"),
            message:
              videos === 1
                ? t("With these limits 1 video ({size} GB) is deleted within the hour, and it can't be recovered. Stats, notes and clips stay.", vars)
                : t("With these limits {n} videos ({size} GB) are deleted within the hour, the oldest first, and they can't be recovered. Stats, notes and clips stay.", vars),
            confirmText: t("Save and delete"),
            destructive: true,
          });
          if (!ok) {
            pintar(antes);
            return;
          }
        }
      }
      await setAppConfig(nuevo);
      setConfig((prev) => (prev ? { ...prev, ...nuevo } : prev));
      // La barra de la cuota se queda mintiendo si no se relee: es el mismo
      // número que se acaba de cambiar.
      refreshDisk();
    } catch (e) {
      pintar(antes);
      showError(t("Error: {msg}", { msg: String(e) }));
    }
  };

  const handlePickDirectory = async () => {
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath: config?.save_directory || undefined,
    });
    if (selected === null) {
      return;
    } else {
      // Otra carpeta puede ser otro volumen: lo ocupado y lo libre cambian.
      handleSaveConfig({ save_directory: selected as string }).then(refreshDisk).catch(() => {});
    }
  };

  // El mantenimiento de la biblioteca. Al llegar "done" se apaga la línea:
  // dejarla puesta en 140/140 haría creer que sigue trabajando.
  useEffect(() => {
    let vivo = true;
    let quitar: (() => void) | null = null;
    listen<MaintenanceProgress>("library_maintenance", (e) => {
      if (!vivo) return;
      setMaint(e.payload?.phase === "done" ? null : e.payload ?? null);
    })
      .then((f) => { if (vivo) quitar = f; else f(); })
      .catch(console.error);
    return () => { vivo = false; if (quitar) quitar(); };
  }, []);

  /**
   * Escribe el zip donde diga el usuario.
   *
   * No lleva los vídeos: son el 99,9% del peso y se pueden volver a grabar. Lo
   * que no se puede recuperar es lo que escribiste tú.
   */
  const handleExportBackup = async () => {
    const destino = await open({
      directory: true,
      multiple: false,
      title: t("Choose where to save the backup"),
    });
    if (destino === null) return;
    setBackupBusy("export");
    try {
      const zip = await exportBackup(destino as string);
      toast({
        title: t("Backup saved"),
        body: zip,
        tone: "success",
        action: { label: t("Reveal"), onClick: () => { revealItemInDir(zip).catch(() => {}); } },
      });
    } catch (e) {
      showError(t("Couldn't export the backup: {msg}", { msg: String(e) }));
    } finally {
      setBackupBusy(null);
    }
  };

  /**
   * Vacía el índice de resúmenes. Los totales de Home, Coach y Patrones se
   * guardan ya calculados y solo se rehacen cuando cambia algo de la
   * biblioteca; esto es la salida por si alguno se quedara viejo.
   */
  const handleRebuildIndex = async () => {
    setBackupBusy("index");
    try {
      await rebuildIndex();
      // Que los resúmenes montados se pidan de nuevo ya.
      useAppStore.setState((s) => ({ analisis: s.analisis + 1 }));
      toast({ title: t("Summaries will be recalculated"), tone: "success" });
    } catch (e) {
      showError(String(e));
    } finally {
      setBackupBusy(null);
    }
  };

  /** Restaura una copia. Es aditiva: nunca pisa lo que ya tenga contenido. */
  const handleImportBackup = async () => {
    const elegido = await open({
      multiple: false,
      filters: [{ name: "Backup", extensions: ["zip"] }],
      title: t("Pick a backup to restore"),
    });
    if (elegido === null) return;
    const ok = await showConfirm({
      title: t("Restore a backup"),
      message: t("Nothing here is overwritten: only what is missing gets filled in. Games whose video is gone are recreated without it."),
      confirmText: t("Restore"),
      cancelText: t("Cancel"),
    });
    if (!ok) return;
    setBackupBusy("import");
    try {
      const r = await importBackup(elegido as string);
      // La biblioteca se relee: si no, las partidas recién restauradas no
      // aparecen hasta cambiar de pantalla y volver.
      useAppStore.getState().refreshMatches().catch(() => {});
      toast({
        tone: "success",
        title: t("Backup restored"),
        body: t("Games completed: {n} · recreated without video: {m} · skipped: {s}", {
          n: r.restored,
          m: r.created_without_video,
          s: r.skipped,
        }),
        // Tres cifras que se leen una vez y no vuelven a salir.
        duration: 0,
      });
    } catch (e) {
      showError(t("Couldn't import the backup: {msg}", { msg: String(e) }));
    } finally {
      setBackupBusy(null);
    }
  };

  /** Carpeta espejo: cada JSON de partida se copia ahí al guardarlo. */
  const handlePickMirror = async () => {
    const elegido = await open({
      directory: true,
      multiple: false,
      defaultPath: config?.backup_mirror_dir || undefined,
    });
    if (elegido === null) return;
    handleSaveConfig({ backup_mirror_dir: elegido as string }).catch(() => {});
  };

  /**
   * Vuelve a lanzar el asistente de primer arranque.
   *
   * No es un reset: aparece encima de la app con lo que ya está configurado
   * dentro. Se confirma igual porque tapa la pantalla entera y desde fuera
   * parece que la app se ha reiniciado.
   */
  const handleRestartOnboarding = async () => {
    const ok = await showConfirm({
      title: t("Run setup again"),
      message: t("The setup wizard opens over the app, with what you already configured inside. Nothing is deleted."),
      confirmText: t("Run setup"),
      cancelText: t("Cancel"),
    });
    if (!ok) return;
    await restartOnboarding();
  };

  /** Abre la carpeta de grabaciones en el explorador. */
  const handleOpenDirectory = async () => {
    if (!config?.save_directory) return;
    try {
      await revealItemInDir(config.save_directory);
    } catch (e) {
      showError(t("Error: {msg}", { msg: String(e) }));
    }
  };

  const handleApiKeyChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const riot_api_key = e.target.value;
    setConfig((prev) => (prev ? { ...prev, riot_api_key } : prev));
  };

  // Guarda y, acto seguido, le pregunta a Riot si la clave sirve. Guardar sin
  // comprobar es lo que dejaba al usuario creyendo que estaba lista.
  const handleApiKeyBlur = async () => {
    if (!config?.riot_api_key.trim()) {
      setKeyState(null);
      return;
    }
    setKeyState("saving");
    setKeyMsg("");
    try {
      await handleSaveConfig({ riot_api_key: config.riot_api_key });
      await checkRiotKey({ fresh: true });
      setKeyState("ok");
    } catch (e) {
      setKeyState("bad");
      setKeyMsg(String(e).replace(/^Error:\s*/, ""));
    }
  };

  // Sin esto la clave sólo se guardaba al perder el foco: quien la pegaba y salía
  // del panel directo se quedaba sin guardarla, y sin ningún aviso.
  const handleApiKeyKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") {
      e.currentTarget.blur();
    }
  };

  /** Arranca una grabación manual con el id dado. Devuelve si arrancó. */
  const startManual = async (id: string): Promise<boolean> => {
    setIsProcessing(true);
    setStatusMsg(t("Starting test recording…"));
    try {
      await startManualRecording(id);
      setIsRecording(true);
      setStatusMsg(t("Recording in progress. You can use your PC."));
      return true;
    } catch (err) {
      setStatusMsg(t("Error: {msg}", { msg: String(err) }));
      showError(t("Failed to start: {msg}", { msg: String(err) }));
      return false;
    } finally {
      setIsProcessing(false);
    }
  };

  const handleStartManual = async () => {
    if (!manualId.trim()) {
      showError(t("Enter an ID or name for the test recording"));
      return;
    }
    await startManual(manualId.trim());
  };

  const handleStopManual = async () => {
    setIsProcessing(true);
    setStatusMsg(t("Stopping and saving clip…"));
    try {
      await stopManualRecording();
      setIsRecording(false);
      // Decía "la sección Partidas", que ya no existe: ese panel es Biblioteca.
      setStatusMsg(t("Clip saved successfully. Check the Library section."));
      setManualId("");
      toast({ tone: "success", title: t("Clip saved successfully.") });
    } catch (err) {
      setStatusMsg(t("Failed to stop: {msg}", { msg: String(err) }));
      showError(t("Failed to stop: {msg}", { msg: String(err) }));
    } finally {
      setIsProcessing(false);
    }
  };

  /**
   * La prueba de 10 segundos: la misma grabación manual de Diagnóstico, con un
   * nombre automático y parada sola. El backend no tiene duración fija, así que
   * la cuenta la lleva el panel; la grabación se para aunque cambies de
   * categoría porque el panel se queda montado.
   */
  const handleQuickTest = async () => {
    if (isRecording || isProcessing || testLeft !== null) return;
    const stamp = new Date().toISOString().slice(0, 19).replace(/[-:]/g, "").replace("T", "-");
    if (!(await startManual(`test-${stamp}`))) return;
    // La cuenta atrás va en el propio botón; la nota de la tira se queda con
    // «Grabación en curso», que no la repite.
    for (let s = QUICK_TEST_SECONDS; s > 0; s--) {
      if (alive.current) setTestLeft(s);
      await sleep(1000);
    }
    if (alive.current) setTestLeft(null);
    await handleStopManual();
  };

  /** Comprobar a mano. El backend deja el paquete descargado, no lo instala. */
  const checkForUpdates = async () => {
    setIsUpdating(true);
    setUpdateMsg(t("Checking for updates…"));
    try {
      const found = await checkForUpdateNow();
      if (found) {
        setPending(found);
        setUpdateMsg("");
      } else {
        setUpToDate(true);
        setUpdateMsg(t("Your app is already on the latest version."));
        toast({ tone: "success", title: t("Your app is already up to date.") });
      }
    } catch (err) {
      console.error(err);
      setUpdateMsg(t("Failed to check for updates."));
      showError(t("Update error: {msg}", { msg: String(err) }));
    } finally {
      setIsUpdating(false);
      setIsDownloading(false);
    }
  };

  /** Instalar lo ya descargado: son segundos, y la app vuelve sola. */
  const installUpdate = async () => {
    setIsInstalling(true);
    setUpdateMsg(t("Installing update…"));
    try {
      // En Windows esto no vuelve: el instalador toma el relevo y mata el proceso.
      await installPendingUpdate();
    } catch (err) {
      console.error(err);
      // Si falla, el proceso sigue vivo: hay que quitar el velo o la ventana se
      // queda tapada para siempre.
      setIsInstalling(false);
      if (esPorPartidaEnCurso(err)) {
        // El paquete sigue listo: se instala cuando acabe la partida.
        setUpdateMsg(t("There is a game being recorded. Install when it ends."));
        return;
      }
      setPending(null);
      setUpdateMsg(t("Failed to check for updates."));
      showError(t("Update error: {msg}", { msg: String(err) }));
    }
  };

  const hayProxy = !!config?.riot_proxy_url?.trim();
  // Con "auto" ya resuelto, decirlo: si no, no hay forma de saber si funcionó.
  const etiquetaAuto = config?.riot_platform_detected
    ? t("Auto (detected: {region})", { region: platformLabel(config.riot_platform_detected) })
    : t("Auto");

  const audioReady = audio?.ready_for_game_audio ?? false;
  // El motor libobs no elige dispositivo: captura el loopback de la salida por
  // defecto y el backend lo nombra con el id interno de la fuente de OBS
  // ("OBS wasapi_output_capture (loopback)"). Eso no se enseña tal cual.
  const audioLabel = !audioReady
    ? t("No capture device")
    : !audio?.system_audio_device || /wasapi_output_capture/i.test(audio.system_audio_device)
      ? t("Default Windows output")
      : audio.system_audio_device;
  const diskPct = disk && disk.total_bytes > 0 ? Math.round((disk.used_bytes / disk.total_bytes) * 100) : null;
  // El aviso mira las DOS cosas: llenar la cuota solo borra lo viejo, pero
  // quedarse sin disco para la grabadora es que no se graba.
  const freeGb = disk && disk.drive_total_bytes > 0 ? disk.free_bytes / 1024 ** 3 : null;
  const discoApretado = freeGb !== null && freeGb < 3;
  const diskBad = (diskPct !== null && diskPct > 90) || discoApretado;
  const testBusy = isProcessing || testLeft !== null;

  // Tema actual dicho con su nombre, para el lado de «Apariencia» en la nav.
  const themeLabel = THEMES.find((th) => th.code === theme)?.label;

  /**
   * La prueba de 10 segundos: la acción oro de Grabación y de Diagnóstico.
   * Mientras corre, el spinner y la cuenta atrás viven en el propio botón.
   * Deshabilitada mientras graba otra cosa (una partida o una prueba manual):
   * el «parar» vive en Diagnóstico, para no cortar una partida real por un
   * botón que decía «prueba».
   */
  const quickTestButton = (
    <Button
      variant="primary"
      icon={<Play size={16} />}
      onClick={handleQuickTest}
      loading={testLeft !== null}
      loadingLabel={testLeft !== null ? t("Testing… {n} s left", { n: testLeft }) : undefined}
      disabled={testLeft === null && (isProcessing || isRecording)}
      title={t("Records your screen for 10 seconds and saves it to the Library, so you can check video and sound before a real match.")}
    >
      {t("10-second test")}
    </Button>
  );

  const maintText = maint
    ? t("Updating library: {phase} {done}/{total}", {
        phase: t(maint.phase),
        done: maint.done,
        total: maint.total,
      })
    : "";

  /* ------------------------------------------------------------- Grabación */
  const recordingView = (
    <>
      {/* El grabador (grabando / en espera) y el disco libre ya se ven siempre
          en la barra de título: aquí solo lo que comprueba la cadena de
          captura y no está en ningún otro sitio. */}
      <DiagStrip
        label={t("Diagnostics")}
        cells={[
          // El sonido del juego no va aquí: su fila, dos bloques más abajo, ya
          // lo dice (y en rojo si falta) con su «Volver a detectar».
          { label: t("Encoder"), tone: recorderKnown ? "ok" : "bad", value: ENCODER_LABEL },
        ]}
        action={quickTestButton}
        note={(statusMsg || maint) && [statusMsg, maintText].filter(Boolean).join(" · ")}
      />

      {/* La receta para arreglar el audio solo aparece cuando hace falta. */}
      {!audioReady && (
        <details className="fold fold--warn">
          <summary>{t("How to enable game sound capture")}</summary>
          {/* El motor es libobs: captura el loopback de la salida de audio por
              defecto (wasapi_output_capture). No hay dispositivo virtual que
              instalar; lo único que puede faltar es una salida activa. */}
          <p className="note">
            {t("Game sound is captured from your default Windows output device (everything you hear through it), so there is nothing to install. If no device shows up, connect or enable your speakers or headphones, set them as the default output in Windows sound settings, and hit Re-detect. Until then, videos are recorded without sound.")}
          </p>
        </details>
      )}

      <section className="card stg-card">
        <Row label={t("Quality")} desc={t("Constant quality: a lower CQ is sharper and heavier.")}>
          <Segmented
            label={t("Quality")}
            value={video?.quality}
            onChange={(q) => video && saveVideo(video.fps, q)}
            options={[
              { value: "High" as const, label: t("High"), title: t("Constant quality {cq}", { cq: 20 }) },
              { value: "Medium" as const, label: t("Medium"), title: t("Constant quality {cq}", { cq: 23 }) },
              { value: "Low" as const, label: t("Low"), title: t("Constant quality {cq}", { cq: 26 }) },
            ]}
          />
        </Row>

        <Row label={t("Frame rate")} desc={t("Encoded on the GPU (NVENC), so your in-game FPS is untouched.")}>
          <Segmented
            label={t("Frame rate")}
            value={video?.fps}
            onChange={(f) => video && saveVideo(f, video.quality)}
            options={[60, 30].map((f) => ({ value: f, label: `${f} FPS` }))}
          />
        </Row>

        {/* Antes esto no se podía elegir: se grababa a 1080p siempre, así que
            quien juega a 1440p perdía resolución de balde. */}
        <Row label={t("Resolution")} desc={t("Native records at the game's window size (up to 1440p)")}>
          <Segmented
            label={t("Resolution")}
            value={video?.resolution ?? "native"}
            onChange={(r) => video && saveVideo(video.fps, video.quality, r)}
            options={[
              { value: "native" as const, label: t("Native") },
              { value: "1080p" as const, label: "1080p" },
              { value: "1440p" as const, label: "1440p" },
            ]}
          />
        </Row>

        <Row label={t("Save replay")} desc={t("Saves the last 30 seconds as a clip while recording")}>
          <HotkeyCapture
            value={hotkeys?.replay ?? ""}
            disabled={hotkeys === null}
            onCapture={handleSaveHotkey}
          />
        </Row>

        {/* No hay nada que elegir: el motor captura el loopback del dispositivo
            de salida por defecto. Se enseña cuál es y se puede volver a mirar. */}
        <Row
          label={t("Game sound")}
          desc={t("Source recorded alongside the video. If the test has no sound, detect again.")}
        >
          <span
            className="stg-field"
            data-tone={audioReady ? undefined : "bad"}
            title={audio?.system_audio_device ?? undefined}
          >
            <span>{audioLabel}</span>
          </span>
          <Button size="sm" icon={<RefreshCw size={12} />} loading={audioLoading} loadingLabel={t("Checking…")} onClick={refreshAudio}>
            {t("Re-detect")}
          </Button>
        </Row>

        <Row label={t("Reset to defaults")} desc={t("Video goes back to 60 FPS, High quality and Native resolution.")}>
          <button className="btn btn--ghost btn--sm" onClick={handleResetVideo}>
            <RotateCcw size={12} />
            {t("Reset")}
          </button>
        </Row>
      </section>

      {/* La documentación que estaba suelta en dos tarjetas: sigue disponible,
          pero plegada. No es algo que se ajuste. */}
      <details className="fold">
        <summary>{t("How automatic recording works")}</summary>
        <ul className="fold__list">
          <li>{t("The background service connects to the in-game API on port 2999 when a match starts.")}</li>
          <li>{t("It records locally with hardware encoding, at the resolution you picked, so your FPS is untouched.")}</li>
          <li>{t("It logs kills, deaths, assists and objectives with their timestamps.")}</li>
          <li>{t("It saves everything when the match ends, with no action from you.")}</li>
          <li>{t("The capture engine ships with the app, so there is nothing else to install.")}</li>
        </ul>
      </details>
    </>
  );

  /* ---------------------------------------------------------- Almacenamiento */
  const storageView = (
    <>
      <section className="card stg-card">
        {/* La cuota y el disco, separados: no son la misma cifra y confundirlos
            es lo que dejaba "20% usado" en un disco que ya no admitía grabar. */}
        <DiskMeter disk={disk} />

        <Row label={t("Save location")} desc={t("Directory where videos and clips are saved")} wrap>
          <input
            type="text"
            className="field field--path"
            value={config?.save_directory ?? ""}
            readOnly
            title={config?.save_directory ?? ""}
          />
          {/* El campo es de solo lectura, así que sin esto la ruta se veía pero
              no se podía ir a ella: había que copiarla a mano al explorador. */}
          <button
            onClick={handleOpenDirectory}
            className="btn btn--ghost btn--sm"
            disabled={!config?.save_directory}
            title={t("Open folder")}
          >
            <FolderOpen size={13} />
            {t("Open folder")}
          </button>
          <button onClick={handlePickDirectory} className="btn btn--ghost btn--sm">{t("Change")}</button>
        </Row>

        <Row
          label={t("Max storage quota (GB)")}
          desc={t("The oldest videos are deleted first when recordings go over this. Stats and notes stay. Minimum {n} GB.").replace("{n}", String(MIN_STORAGE_GB))}
        >
          <input
            type="number"
            min={MIN_STORAGE_GB}
            className="field field--num"
            value={storageDraft}
            onChange={(e) => setStorageDraft(e.target.value)}
            onBlur={() => {
              guardarLimites({ max_storage_gb: clampStorageGb(storageDraft) });
            }}
          />
        </Row>

        <Row
          label={t("Auto-prune age (days)")}
          desc={t("Deletes videos older than this; stats, notes and clips stay. 0 disables it. Imported VODs and matches with favourited clips are never touched.")}
        >
          <input
            type="number"
            min="0"
            className="field field--num"
            value={pruneDraft}
            onChange={(e) => setPruneDraft(e.target.value)}
            onBlur={() => {
              guardarLimites({ auto_prune_days: clampPruneDays(pruneDraft) });
            }}
          />
        </Row>

        <Row
          label={t("Reset to defaults")}
          desc={t("Storage quota goes back to {n} GB and auto-prune is turned off. Your save location is not touched.", { n: STORAGE_DEFAULTS.max_storage_gb })}
        >
          <button className="btn btn--ghost btn--sm" onClick={handleResetStorage}>
            <RotateCcw size={12} />
            {t("Reset")}
          </button>
        </Row>
      </section>

      <div className="stg-grp">
        <span className="u-label">{t("Backup")}</span>
        <p className="note">{t("Notes, flags, stats and settings. Videos are not included.")}</p>
      </div>

      <section className="card stg-card">
        <Row
          label={t("Backup file")}
          desc={t("A single zip you can keep anywhere. Restoring it only fills in what is missing here.")}
          wrap
        >
          <button
            onClick={handleExportBackup}
            className="btn btn--ghost btn--sm"
            disabled={backupBusy !== null}
          >
            <Download size={13} />
            {backupBusy === "export" ? t("Exporting…") : t("Export backup…")}
          </button>
          <button
            onClick={handleImportBackup}
            className="btn btn--ghost btn--sm"
            disabled={backupBusy !== null}
          >
            <Upload size={13} />
            {backupBusy === "import" ? t("Restoring…") : t("Import backup…")}
          </button>
        </Row>

        <Row
          label={t("Mirror folder")}
          desc={t("Point this at a OneDrive or Google Drive folder and every note and stat is synced automatically.")}
          wrap
        >
          <input
            type="text"
            className="field field--path"
            value={config?.backup_mirror_dir || ""}
            placeholder={t("Not set")}
            readOnly
            title={config?.backup_mirror_dir || ""}
          />
          <button onClick={handlePickMirror} className="btn btn--ghost btn--sm">
            <Archive size={13} />
            {t("Change")}
          </button>
          <button
            onClick={() => handleSaveConfig({ backup_mirror_dir: "" }).catch(() => {})}
            className="btn btn--ghost btn--sm"
            disabled={!config?.backup_mirror_dir}
            title={t("Turn the mirror off")}
          >
            <X size={13} />
            {t("Clear")}
          </button>
        </Row>

        <Row
          label={t("Saved summaries")}
          desc={t("Home, Coach and Patterns keep their totals ready and only redo them when your library changes. If a number looks out of date, recalculate them.")}
          wrap
        >
          <button
            onClick={handleRebuildIndex}
            className="btn btn--ghost btn--sm"
            disabled={backupBusy !== null}
          >
            <RefreshCw size={13} />
            {backupBusy === "index" ? t("Recalculating…") : t("Recalculate")}
          </button>
        </Row>
      </section>
    </>
  );

  /* -------------------------------------------------------------- Apariencia */
  // Los dos se aplican al momento y se guardan en la config del backend; los
  // proveedores escriben además la pista de arranque (`lr-boot`) para que el
  // próximo arranque salga ya con este tema y este idioma, sin fogonazo.
  const appearanceView = (
    <section className="card stg-card">
      <Row
        label={t("Theme")}
        desc={t("System follows Windows. Neither theme uses pure black or pure white.")}
      >
        <Segmented
          label={t("Theme")}
          value={theme}
          onChange={(th) => setTheme(th)}
          options={THEME_ORDER.map((code) => ({
            value: code,
            label: t(THEMES.find((th) => th.code === code)?.label ?? code),
          }))}
        />
      </Row>

      <Row
        label={t("Interface size")}
        desc={t("Scales text and everything else. Automatic grows it on screens wider than 1920 px.")}
      >
        <Segmented
          label={t("Interface size")}
          value={config?.ui_scale ?? 0}
          onChange={(v) => handleSaveConfig({ ui_scale: v }).catch(() => {})}
          options={[...new Set([...UI_SCALES, config?.ui_scale ?? 0])].map((v) => ({
            value: v,
            label:
              v === 0
                ? uiScaleAuto
                  ? `${t("Auto")} · ${withPercent(Math.round(uiScaleAuto * 100))}`
                  : t("Auto")
                : withPercent(Math.round(v * 100)),
          }))}
        />
      </Row>

      <Row label={t("Language")} desc={t("Interface language. Saved with your settings.")}>
        <Segmented
          label={t("Language")}
          value={lang}
          onChange={(l) => setLang(l)}
          options={LANGUAGES.map((l) => ({ value: l.code as Language, label: l.label }))}
        />
      </Row>
    </section>
  );

  /* ----------------------------------------------------------- Cuenta y Riot */
  const accountView = (
    <section className="card stg-card">
      <Row
        label={t("Riot API key")}
        wrap
        desc={
          // La advertencia de las 24 h solo aplica a quien usa SU clave: con
          // un proxy configurado la pone el servidor y aquí no caduca nada.
          hayProxy
            ? t("Needed for the scoreboard and your stats. Your proxy is providing the key, so you do not need one here.")
            : t("Needed for the scoreboard and your stats. Saved when you leave the field. A development key expires every 24 hours; a personal one does not.")
        }
      >
        <input
          type={showKey ? "text" : "password"}
          className="field"
          placeholder="RGAPI-…"
          value={config?.riot_api_key ?? ""}
          disabled={config === null}
          onChange={handleApiKeyChange}
          onBlur={handleApiKeyBlur}
          onKeyDown={handleApiKeyKeyDown}
        />
        {/* Pegar una clave a ciegas y no poder comprobar que entró entera era
            la mitad de los "no me funciona". */}
        <button
          className="btn btn--icon btn--sm"
          onClick={() => setShowKey((v) => !v)}
          title={showKey ? t("Hide key") : t("Show key")}
          aria-label={showKey ? t("Hide key") : t("Show key")}
        >
          {showKey ? <EyeOff size={14} /> : <Eye size={14} />}
        </button>
        {keyState !== null && (
          <span className="u-meta stg-keystate" data-tone={keyState}>
            {keyState === "saving" && t("Checking…")}
            {keyState === "ok" && t("Key saved and working")}
            {keyState === "bad" && (keyMsg || t("The key is not valid"))}
          </span>
        )}
        <button
          className="btn btn--ghost btn--sm"
          onClick={() => openUrl(RIOT_DEV_PORTAL)}
        >
          {t("Get a key at developer.riotgames.com")}
        </button>
      </Row>

      {/* La app nació clavada en LAN: fuera de América no llegaba nada de
          Riot y sin explicación. "Auto" lo averigua con tus partidas. */}
      <Row
        label={t("Region")}
        desc={t("Where you play. Auto figures it out from your recent matches the first time.")}
      >
        <Select
          label={t("Region")}
          className="select--block"
          value={config?.riot_platform ?? "auto"}
          disabled={config === null}
          onChange={(v) => handleSaveConfig({ riot_platform: v })}
          options={[
            { value: "auto", label: etiquetaAuto },
            ...RIOT_PLATFORMS.map((p) => ({ value: p.code, label: p.label })),
          ]}
        />
      </Row>

      <Row
        label={t("First-run setup")}
        desc={t("The setup wizard opens over the app, with what you already configured inside. Nothing is deleted.")}
      >
        <button onClick={handleRestartOnboarding} className="btn btn--ghost btn--sm">
          <Wand2 size={13} />
          {t("Run setup")}
        </button>
      </Row>
    </section>
  );

  /* ---------------------------------------------------------------- Avanzado */
  const advancedView = (
    <section className="card stg-card">
      <Row
        label={t("Minimap scale")}
        desc={t("Read from League's settings at the start of each game, so minimap clicks are measured on your real minimap. Type a value from 0 to 3 only if the detected one is wrong; empty means automatic. Changing it recalculates past games in the background.")}
      >
        <span className="u-meta" title={minimapHud?.install_dir}>
          {minimapHud === undefined
            ? t("Detecting…")
            : minimapHud === null
              ? t("League's settings not found")
              : t("Detected: {scale}, {side}", {
                  scale: formatDecimal(minimapHud.minimap_scale, 1),
                  side: minimapHud.flip_minimap ? t("left side") : t("right side"),
                })}
        </span>
        <input
          type="number"
          min={0}
          max={MAX_MINIMAP_SCALE}
          step={0.1}
          className="field field--num"
          placeholder={t("Auto")}
          aria-label={t("Minimap scale")}
          value={minimapDraft}
          disabled={config === null}
          onChange={(e) => setMinimapDraft(e.target.value)}
          onBlur={() => {
            const v = parseMinimapOverride(minimapDraft);
            setMinimapDraft(v === null ? "" : String(v));
            if (v !== (config?.minimap_scale_override ?? null)) {
              handleSaveConfig({ minimap_scale_override: v });
            }
          }}
        />
      </Row>

      <Row
        label={t("Riot proxy URL")}
        desc={t("A server that holds the Riot key for you: with one, you never need your own key or to renew it.")}
      >
        <input
          type="text"
          className="field"
          placeholder="https://…"
          value={proxyDraft}
          disabled={config === null}
          onChange={(e) => setProxyDraft(e.target.value)}
          onBlur={() => {
            const url = proxyDraft.trim().replace(/\/+$/, "");
            setProxyDraft(url);
            if (url !== (config?.riot_proxy_url ?? "")) {
              handleSaveConfig({ riot_proxy_url: url });
            }
          }}
        />
      </Row>

      <Row
        label={t("Analyze games on their own")}
        desc={t("After each game, reads the map, your health and the waves from the video: a few minutes in the background. It stops if another game starts.")}
      >
        <Segmented
          label={t("Analyze games on their own")}
          value={config ? (config.analyze_after_game ? "on" : "off") : null}
          onChange={(on) => handleSaveConfig({ analyze_after_game: on === "on" }).catch(() => {})}
          options={[
            { value: "off" as const, label: t("Off") },
            { value: "on" as const, label: t("On") },
          ].map((o) => ({ ...o, disabled: config === null }))}
        />
      </Row>

      <Row label={t("AI dataset generator")} desc={t("Extracts frames at the moment of each click to train the detector. Off unless you are working on the model.")}>
        {/* Apagado/Activado con el mismo segmentado que el resto del
            formulario: la casilla nativa de 16 px era la única pieza del
            navegador que quedaba en Ajustes, y un objetivo demasiado pequeño. */}
        <Segmented
          label={t("AI dataset generator")}
          value={config ? (config.auto_dataset_generator ? "on" : "off") : null}
          onChange={(on) => handleSaveConfig({ auto_dataset_generator: on === "on" }).catch(() => {})}
          options={[
            { value: "off" as const, label: t("Off") },
            { value: "on" as const, label: t("On") },
          ].map((o) => ({ ...o, disabled: config === null }))}
        />
      </Row>

      {/* Tres estados: bajando (barra), lista (botón de instalar) y al día
          (botón de comprobar). La descarga ya no la dispara este botón: viene
          hecha de fondo, así que instalar son segundos. */}
      <Row
        label={t("Updates")}
        desc={
          isDownloading
            ? updateMsg
            : pending
              ? t("Version {v} downloaded and ready. Installing takes a few seconds and the app reopens by itself.").replace("{v}", pending.version)
              : (updateMsg || (appVersion ? t("Version {v} installed.").replace("{v}", appVersion) : ""))
        }
      >
        {isDownloading ? (
          <div className="upd">
            <span className="upd__track"><span className="upd__fill" style={{ "--p": downloadProgress / 100 } as React.CSSProperties} /></span>
            <span className="u-metric stg-upd-pct">{withPercent(downloadProgress)}</span>
          </div>
        ) : pending ? (
          <button onClick={installUpdate} className="btn btn--ghost btn--sm">
            {t("Restart and install")}
          </button>
        ) : (
          <button onClick={checkForUpdates} disabled={isUpdating} className="btn btn--ghost btn--sm">
            {isUpdating ? t("Checking…") : t("Check for updates")}
          </button>
        )}
      </Row>
    </section>
  );

  /* ------------------------------------------------------------- Diagnóstico */
  // El cliente de League en una línea: fase, cola e id de la partida.
  const lcuText = !lcu
    ? "—"
    : !lcu.connected
      ? t("Not detected")
      : [
          lcu.phase ? (LCU_PHASES[lcu.phase] ? t(LCU_PHASES[lcu.phase]) : lcu.phase) : null,
          lcu.queue_id != null ? t(queueKey(lcu.queue_id)) : null,
          // En partida, el id de Match-V5 tal cual ("LA1_…"); fuera, la
          // plataforma sola, que es lo que hará falta para formarlo.
          lcu.game_id != null
            ? `${lcu.platform_id ? `${lcu.platform_id}_` : ""}${lcu.game_id}`
            : lcu.platform_id,
        ]
          .filter(Boolean)
          .join(" · ");

  const diagnosticsView = (
    <>
      {/* Arriba, el estado de lo que graba y lo que lee, con la prueba como
          única acción oro; debajo, las herramientas a mano. */}
      <DiagStrip
        label={t("Diagnostics")}
        cells={[
          {
            label: t("Recorder"),
            tone: isRecording ? "rec" : recorderKnown ? "ok" : "bad",
            value: isRecording ? t("Recording") : recorderKnown ? t("Idle") : "—",
          },
          {
            label: t("League client"),
            tone: lcu?.connected ? "ok" : "off",
            value: lcuText,
            title: t("Read-only. Gives the queue and the exact game ID, so the Riot sync doesn't have to guess by duration."),
          },
        ]}
        action={quickTestButton}
        note={(statusMsg || maint) && [statusMsg, maintText].filter(Boolean).join(" · ")}
      />

      <section className="card stg-card">
        {/* Grabar a mano no es un ajuste: es algo que se ejecuta. La prueba de
            10 segundos de arriba es esta misma con nombre automático. */}
        <Row label={t("Manual test recording")} desc={t("Checks that capture and GPU encoding work before trusting a real match.")}>
          {isRecording ? (
            <button onClick={handleStopManual} disabled={testBusy} className="btn btn--ghost btn--sm">
              {testLeft !== null ? t("Testing… {n} s left", { n: testLeft }) : t("Stop and save")}
            </button>
          ) : (
            <>
              <input
                type="text"
                className="field stg-name"
                placeholder={t("name")}
                aria-label={t("name")}
                value={manualId}
                onChange={(e) => setManualId(e.target.value)}
                disabled={testBusy}
              />
              <button onClick={handleStartManual} disabled={testBusy} className="btn btn--ghost btn--sm">
                {t("Record screen")}
              </button>
            </>
          )}
        </Row>
      </section>

      <div className="stg-grp">
        <span className="u-label">
          {t("Detected audio devices")}
          {audio && audio.all_devices.length > 0 ? ` (${audio.all_devices.length})` : ""}
        </span>
        <Button size="sm" icon={<RefreshCw size={12} />} loading={audioLoading} loadingLabel={t("Checking…")} onClick={refreshAudio}>
          {t("Re-detect")}
        </Button>
      </div>

      {/* Solo la lista: la fuente que se graba ya se elige y se ve en Grabación
          (antes salía tres veces entre las dos categorías). */}
      <section className="card stg-card">
        <div className="stg-row">
          {audio && audio.all_devices.length > 0 ? (
            <ul className="stg-list stg-row__full">
              {audio.all_devices.map((d) => (
                <li key={d} {...(d === audio.system_audio_device ? { "data-used": true } : {})}>
                  {d}{d === audio.system_audio_device ? ` ← ${t("used for the game")}` : ""}
                </li>
              ))}
            </ul>
          ) : (
            <p className="stg-row__help stg-row__full">
              {t("No device list: the recorder captures the loopback of the default Windows output device.")}
            </p>
          )}
        </div>
      </section>
    </>
  );

  const views: Record<Category, React.ReactNode> = {
    recording: recordingView,
    storage: storageView,
    account: accountView,
    appearance: appearanceView,
    advanced: advancedView,
    diagnostics: diagnosticsView,
  };

  return (
    <div className="stg panel-enter" ref={scrollRef}>
      {isInstalling && (
        <div className="updv" role="status" aria-live="polite">
          <div className="updv__card">
            <RefreshCw size={22} className="stg-updv-spin" />
            <span className="updv__title">{t("Installing update…")}</span>
            <span className="updv__note">
              {t("The app will close and reopen by itself when it finishes. Do not close it.")}
            </span>
          </div>
        </div>
      )}

      <div className="stg__wrap">
        {/* El título, en la barra (piel A). La entradilla, aquí, como en
            Entrenamiento y Análisis: con la columna centrada, en la barra no
            cabía entera. */}
        <ScreenTitle align="form" title={t("Settings")} />
        <p className="stg__sub t-body">{t("What the recorder does, where it saves, and how it talks to Riot.")}</p>

        <div className="stg__body">
          <nav className="stg-nav" aria-label={t("Settings categories")}>
            {CATEGORIES.map((c) => (
              <button
                key={c.key}
                type="button"
                className="stg-nav__btn"
                onClick={() => setCategory(c.key)}
                {...(category === c.key ? { "aria-current": "page" as const } : {})}
              >
                <span className="stg-nav__label">{t(c.label)}</span>
                {c.key === "storage" && diskPct !== null && (
                  // El aviso de disco que antes llevaba la tira de estado: el
                  // hueco libre ya está en la barra de título, pero que la cuota
                  // o el disco van justos se señala donde se arregla.
                  <span className="stg-nav__meta" {...(diskBad ? { "data-tone": "bad" } : {})}>{withPercent(diskPct)}</span>
                )}
                {/* El tema que hay puesto, para no tener que entrar a mirarlo. */}
                {c.key === "appearance" && themeLabel && (
                  <span className="stg-nav__meta">{t(themeLabel)}</span>
                )}
              </button>
            ))}
            <div className="stg-nav__foot">
              <span className="u-meta">
                {/* "Al día" solo tras una comprobación de verdad en esta sesión. */}
                {appVersion
                  ? pending
                    ? t("Version {v} · update ready", { v: appVersion })
                    : upToDate
                      ? t("Version {v} · up to date", { v: appVersion })
                      : t("Version {v}", { v: appVersion })
                  : "—"}
              </span>
              {pending ? (
                <button type="button" className="stg-nav__link" onClick={installUpdate}>
                  {t("Restart and install")}
                </button>
              ) : (
                <button type="button" className="stg-nav__link" onClick={checkForUpdates} disabled={isUpdating || isDownloading}>
                  {isUpdating ? t("Checking…") : t("Check for updates")}
                </button>
              )}
            </div>
          </nav>

          <div className="stg__col" key={category}>
            {views[category]}
            <p className="u-meta stg-foot">{t("Changes are saved as you make them or when you leave a field.")}</p>
          </div>
        </div>
      </div>
    </div>
  );
};
