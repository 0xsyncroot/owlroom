import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { getHotkeyPlatform } from "../../../hotkeys/platform";
import { openUrl } from "../../../services/tauri/shell";
import { useAppStore } from "../../../stores/useAppStore";
import type { DocumentsAvailability } from "../../../types/documents";
import { PanelHeader } from "../../shared/PanelHeader";
import { Button, Mascot } from "../../ui";
import styles from "./DocumentsLibrary.module.css";

const WEBVIEW2 = "https://developer.microsoft.com/microsoft-edge/webview2/#download";

type Trouble = "not_ready" | "restart" | "webview2" | "webview";

function troubleOf({ reason, restartHelps }: DocumentsAvailability, isWindows: boolean): Trouble {
  if (reason === "not_initialized") return "not_ready";
  if (!isWindows) return "webview";
  return restartHelps ? "restart" : "webview2";
}

/** In the place of the library: why this computer can't show artifacts yet,
 *  and what to do about it. */
export function DocumentsUnavailable({ availability }: { availability: DocumentsAvailability }) {
  const { t } = useTranslation("documents");
  const trouble = troubleOf(availability, getHotkeyPlatform() === "windows");
  const load = useAppStore((s) => s.loadDocumentsAvailability);
  const addToast = useAppStore((s) => s.addToast);
  const isReady = trouble !== "not_ready";
  useEffect(() => {
    // It was too early when the app asked.
    if (!isReady) void load();
  }, [isReady, load]);
  const version = availability.webviewVersion;
  const download = () =>
    openUrl(WEBVIEW2).catch((error) =>
      addToast(t("library.action_failed", { message: String(error) })),
    );
  return (
    <div className={styles.page} data-testid="documents-unavailable">
      <PanelHeader left={<h2 className={styles.title}>{t("library_title")}</h2>} />
      <div className={styles.body}>
        <div className={styles.empty}>
          <Mascot pose={isReady ? "needs-you" : "working"} size={64} />
          <p className={styles.emptyTitle}>{t(`unavailable.${trouble}_title`)}</p>
          <p className={styles.emptyBody}>{t(`unavailable.${trouble}_body`)}</p>
          {trouble === "webview2" && (
            <>
              {version && (
                <p className={styles.emptyBody}>{t("unavailable.webview2_now", { version })}</p>
              )}
              <Button variant="primary" onClick={() => void download()}>
                {t("unavailable.webview2_get")}
              </Button>
              <p className={styles.emptyBody}>{t("unavailable.webview2_offline")}</p>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
