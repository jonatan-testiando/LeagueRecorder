import { useCallback, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { MatchMetadata } from "../../../types";
import { exportErrorClip } from "../../../core/tauri-ipc";
import { useAppStore } from "../../../store/useAppStore";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useDialog } from "../../../components/ui/DialogProvider";
import { useToast } from "../../../components/ui/Toaster";
import { useT } from "../../../core/LanguageProvider";

export type ExportType = "clip" | "error";

/**
 * El recortador: la selección de rango sobre la línea de tiempo, sus dos
 * asideros arrastrables y la exportación a Tauri (clip de vídeo o error con
 * nota).
 *
 * Extraído de `VideoPlayer.tsx` tal cual. El arrastre de los asideros sigue
 * pasando por los pointer handlers de la tira (el hook solo guarda QUÉ asidero
 * está cogido); el componente pregunta `clipDragThumb` en su onPointerMove y
 * llama a `dragThumbTo`.
 */
export function useClipExporter(match: MatchMetadata) {
  const [isClippingMode, setIsClippingMode] = useState<boolean>(false);
  const [clipDragThumb, setClipDragThumb] = useState<"start" | "end" | null>(null);
  const [clipStart, setClipStart] = useState<number>(0);
  const [clipEnd, setClipEnd] = useState<number>(0);
  const [isExporting, setIsExporting] = useState<boolean>(false);
  const [exportType, setExportType] = useState<ExportType>("clip");
  const [errorNote, setErrorNote] = useState<string>("");

  const { showError } = useDialog();
  const { toast } = useToast();
  const t = useT();

  /** Abre (o cierra) el recortador centrado en el instante actual. */
  const toggleClipMode = useCallback(
    (type: ExportType, currentTime: number, duration: number) => {
      setExportType(type);
      setIsClippingMode((abierto) => {
        if (!abierto) {
          setClipStart(Math.max(0, currentTime - 10));
          setClipEnd(Math.min(duration, currentTime + 10));
        }
        return !abierto;
      });
    },
    []
  );

  /** Mueve el asidero cogido a un instante, sin dejar que se cruce con el otro. */
  const dragThumbTo = useCallback(
    (newTime: number) => {
      if (clipDragThumb === "start") setClipStart(Math.min(newTime, clipEnd - 1));
      else if (clipDragThumb === "end") setClipEnd(Math.max(newTime, clipStart + 1));
    },
    [clipDragThumb, clipStart, clipEnd]
  );

  const doExport = useCallback(async () => {
    if (isExporting) return;
    setIsExporting(true);
    try {
      const dur = Math.max(0.1, clipEnd - clipStart);
      let destino = "";
      if (exportType === "clip") {
        destino = await invoke<string>("export_clip", { matchId: match.id, videoPath: match.video_path, startTime: clipStart, duration: dur });
      } else {
        destino = await exportErrorClip(match.id, match.video_path, clipStart, dur, errorNote);
        setErrorNote("");
        // La lista compartida de errores (la que usan el reproductor, Hoy y la
        // galería): el error recién marcado entra en la cola sin reabrir.
        useAppStore.getState().refreshErrorClips().catch(console.error);
      }
      setIsClippingMode(false);
      // "Exported successfully!" no decía dónde: el fichero existía y no había
      // forma de llegar a él sin buscarlo. Se enseña la ruta y se ofrece abrir
      // la carpeta, en un aviso: no hay nada que decidir para seguir viendo.
      toast({
        tone: "success",
        title: t("Clip exported"),
        body: destino ? t("Saved to {path}", { path: destino }) : t("Saved to your clips folder."),
        action: destino
          ? { label: t("Reveal in folder"), onClick: () => { revealItemInDir(destino).catch(() => {}); } }
          : undefined,
      });
    } catch (err) {
      showError(t("Couldn't export the clip: {msg}", { msg: String(err) }));
    } finally {
      setIsExporting(false);
    }
  }, [isExporting, clipStart, clipEnd, exportType, errorNote, match.id, match.video_path, toast, showError, t]);

  return {
    isClippingMode,
    setIsClippingMode,
    clipDragThumb,
    setClipDragThumb,
    clipStart,
    clipEnd,
    isExporting,
    exportType,
    errorNote,
    setErrorNote,
    toggleClipMode,
    dragThumbTo,
    doExport,
  };
}
