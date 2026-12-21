import React from "react";
import { HardDrive, RefreshCw } from "lucide-react";
import { useT } from "../core/LanguageProvider";
import { Button } from "./ui/Button";
import { EmptyState } from "./ui/EmptyState";
import { ScreenTitle } from "./ScreenTitle";

/**
 * La biblioteca no se pudo leer. Una sola pantalla para Hoy, Biblioteca, Coach,
 * Patrones y Tus clics: cada una respondía a su manera (una bienvenida, una
 * carga sin fin, el error en crudo) y todas hacían pensar que las partidas se
 * habían perdido.
 */
export const LibraryError: React.FC<{
  /** El nombre de la pantalla, para la barra de título. */
  title: string;
  /** El motivo que dio el backend. */
  detail: string | null;
  retrying: boolean;
  onRetry: () => void;
}> = ({ title, detail, retrying, onRetry }) => {
  const t = useT();
  return (
    <div className="library-error" role="alert">
      <ScreenTitle title={title} />
      <EmptyState
        icon={<HardDrive />}
        title={t("Couldn't read your library")}
        text={t("Nothing has been deleted: Wardline couldn't open the folder with your games. If it's on an external drive, check that it's connected.")}
        action={
          <Button
            variant="primary"
            icon={<RefreshCw size={16} />}
            loading={retrying}
            loadingLabel={t("Retrying…")}
            onClick={onRetry}
          >
            {t("Retry")}
          </Button>
        }
      />
      {detail && (
        <details className="library-error__detail">
          <summary>{t("Technical detail")}</summary>
          <p>{detail}</p>
        </details>
      )}
    </div>
  );
};
