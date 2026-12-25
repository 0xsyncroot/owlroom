import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { filePageUrl } from "../../services/tauri/filePages";
import { openUrl } from "../../services/tauri";
import {
  createRateLimiter,
  hasUserActivation,
  toOpenableUrl,
} from "../documents/documentFrameMessages";
import { OpenLinkConfirm } from "../documents/OpenLinkConfirm";
import styles from "./FileViewer.module.css";

interface HtmlPageProps {
  workspaceId: string;
  path: string;
  /** Another one loads the page again, with the files beside it. */
  version: number;
}

/**
 * A web page of the project. It runs its scripts, but in an origin of its own
 * that reaches neither the app nor its files (`src/workspace_files/page.rs`).
 * All it can do here is to ask for a link to be opened.
 */
export function HtmlPage({ workspaceId, path, version }: HtmlPageProps) {
  const { t } = useTranslation("chat");
  const frameRef = useRef<HTMLIFrameElement>(null);
  const [src, setSrc] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [link, setLink] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    filePageUrl(workspaceId, path, version).then(
      (url) => !cancelled && setSrc(url),
      (reason) => !cancelled && setError(String(reason)),
    );
    return () => {
      cancelled = true;
    };
  }, [workspaceId, path, version]);

  useEffect(() => {
    const links = createRateLimiter(3, 5000);
    const onMessage = (event: MessageEvent<unknown>) => {
      const frame = frameRef.current;
      if (!frame || event.source !== frame.contentWindow) return;
      const url = linkOf(event.data);
      // Only what the person has just pressed in the page.
      if (!url || !links.allow() || !hasUserActivation(navigator)) return;
      if (document.activeElement === frame) setLink((open) => open ?? url);
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, []);

  if (error) return <div className={styles.center}>{t("file_load_failed", { error })}</div>;
  return (
    <>
      {src && (
        <iframe
          key={src}
          ref={frameRef}
          src={src}
          title={path}
          sandbox="allow-scripts allow-forms allow-modals"
          referrerPolicy="no-referrer"
          className={styles.page}
        />
      )}
      {link && (
        <OpenLinkConfirm
          url={link}
          onOpen={() => {
            setLink(null);
            openUrl(link).catch((reason) => console.warn("openUrl failed:", reason));
          }}
          onCancel={() => setLink(null)}
        />
      )}
    </>
  );
}

function linkOf(message: unknown): string | null {
  if (typeof message !== "object" || message === null) return null;
  const { type, url } = message as { type?: unknown; url?: unknown };
  return type === "owlroom-page-link" ? toOpenableUrl(url) : null;
}
