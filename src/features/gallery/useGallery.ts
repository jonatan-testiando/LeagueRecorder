import { useState, useEffect, useCallback, useRef } from "react";
import { useDialog } from "../../components/ui/DialogProvider";
import { deleteMatches as deleteMatchesIpc, deleteMatchVideos, getRecorderStatus } from "../../core/tauri-ipc";
import { useAppStore } from "../../store/useAppStore";
import { useT } from "../../core/LanguageProvider";

export const useGallery = () => {
  // La lista vive en el store (una sola para toda la app); este hook es quien
  // la mantiene fresca: carga inicial, refresco periódico y fin de grabación.
  const matches = useAppStore(state => state.matches);
  const refreshMatches = useAppStore(state => state.refreshMatches);
  const selectedMatch = useAppStore(state => state.selectedMatch);
  const setSelectedMatch = useAppStore(state => state.setSelectedMatch);
  const [isRecording, setIsRecording] = useState<boolean>(false);
  const [isLoading, setIsLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);

  const { showConfirm, showError } = useDialog();
  const t = useT();

  const fetchMatches = useCallback(async () => {
    try {
      setIsLoading(true);
      setError(null);
      await refreshMatches();

      // Si la partida seleccionada ya no existe (por ejemplo, tras borrarse), deseleccionarla
      const { matches: data, selectedMatch: sel } = useAppStore.getState();
      if (sel && !sel.id.startsWith("vod_") && !data.some(m => m.id === sel.id)) {
        setSelectedMatch(null);
      }
    } catch (err) {
      // Se guarda el motivo en crudo: quien lo pinta (la galería) lo envuelve en
      // una frase traducida. Aquí no hay `t` para la mitad de los casos y el
      // mensaje del backend es lo único que ubica el fallo.
      setError(String(err));
    } finally {
      setIsLoading(false);
    }
  }, [refreshMatches, setSelectedMatch]);

  const checkStatus = useCallback(async () => {
    try {
      const status = await getRecorderStatus();
      setIsRecording(status);
    } catch {
      // Ignorar errores de polling de status
    }
  }, []);

  /**
   * Borrar. Lo que pesa es el vídeo, y el coach compara con el historial: si
   * alguna de las elegidas tiene vídeo, se borran SOLO esos vídeos y las
   * partidas se quedan. Cuando ninguna lo tiene, se borran enteras.
   *
   * Devuelve true solo si el usuario confirmó y se intentó borrar (para que la
   * galería sepa si limpiar la selección).
   *
   * Una sola llamada al backend (`delete_matches`): allí se borra en serie —
   * dos borrados en paralelo pueden pisarse al mudar clips a `recortes/` — y se
   * refresca la caché de disco una vez al final.
   */
  const handleDeleteBatch = useCallback(async (ids: string[]): Promise<boolean> => {
    if (ids.length === 0) return false;
    const conVideo = new Set(
      useAppStore.getState().matches.filter((m) => m.video_path && !m.is_vod).map((m) => m.id)
    );
    const videos = ids.filter((id) => conVideo.has(id));
    const soloVideo = videos.length > 0;
    const n = soloVideo ? videos.length : ids.length;
    const isConfirmed = await showConfirm({
      title: t(soloVideo ? (n === 1 ? "Delete video" : "Delete {n} videos") : n === 1 ? "Delete game" : "Delete {n} games", { n }),
      message: soloVideo
        ? t("The video is deleted for good. Stats, notes and clips stay, and the coach keeps counting the game. Analysis that still has to read the video won't be possible.")
        : t("These games no longer have a video. This permanently deletes their stats and notes, and the coach stops counting them. Clips are kept."),
      confirmText: t("Delete"),
      cancelText: t("Cancel"),
      type: "confirm",
      destructive: true,
    });
    if (!isConfirmed) return false;

    let fallos = 0;
    try {
      fallos = (await (soloVideo ? deleteMatchVideos(videos) : deleteMatchesIpc(ids))).length;
    } catch (e) {
      showError(t("Couldn't delete the games: {msg}", { msg: String(e) }));
      fallos = 0;
    }
    await fetchMatches();
    if (fallos > 0) {
      showError(t("Could not delete {n} of the selected games.", { n: fallos }));
    }
    return true;
  }, [showConfirm, showError, fetchMatches, t]);

  const handleDelete = useCallback(async (id: string) => { await handleDeleteBatch([id]); }, [handleDeleteBatch]);

  useEffect(() => {
    fetchMatches();
    checkStatus();

    // El estado de la grabadora es barato (un bool en memoria): lo consultamos
    // seguido para que el indicador de "grabando" responda al instante.
    const statusInterval = setInterval(checkStatus, 5000);

    // La lista de partidas SÍ es cara de refrescar (lee los JSON de todas las
    // partidas). Como una partida dura ~30 min, basta con refrescarla cada 5 min.
    // Además, la refrescamos al instante cuando termina una grabación (efecto de
    // abajo), así que no perdemos la utilidad de ver la partida nueva enseguida.
    const listInterval = setInterval(() => {
      refreshMatches().catch(() => {});
    }, 5 * 60 * 1000);

    // Con la ventana minimizada o el juego delante, la página está oculta
    // (visibilidad.rs) y sus temporizadores van al ralentí: al volver a verse
    // se pregunta al momento, sin esperar al siguiente sondeo.
    const alVolver = () => {
      if (!document.hidden) checkStatus();
    };
    document.addEventListener("visibilitychange", alVolver);

    return () => {
      clearInterval(statusInterval);
      clearInterval(listInterval);
      document.removeEventListener("visibilitychange", alVolver);
    };
  }, [fetchMatches, checkStatus]);

  // Refresco inmediato de la lista cuando una grabación pasa de activa a inactiva
  // (acaba de terminar una partida): así la nueva grabación aparece al momento
  // sin necesidad de pollear la lista con frecuencia.
  const prevRecording = useRef(false);
  useEffect(() => {
    if (prevRecording.current && !isRecording) {
      refreshMatches().catch(() => {});
    }
    prevRecording.current = isRecording;
  }, [isRecording, refreshMatches]);

  return {
    matches,
    selectedMatch,
    setSelectedMatch,
    isRecording,
    isLoading,
    error,
    refreshMatches: fetchMatches,
    deleteMatch: handleDelete,
    deleteMatches: handleDeleteBatch
  };
};
