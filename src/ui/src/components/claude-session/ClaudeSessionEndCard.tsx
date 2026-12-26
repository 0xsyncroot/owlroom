import type { ReactNode } from "react";
import { Trans, useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeSessionEnd } from "../../types/claudeSession";
import { Button, Mascot, type MascotPose } from "../ui";
import { anyPersonLabel } from "./people";
import styles from "./ClaudeSession.module.css";

interface ClaudeSessionEndCardProps {
  end: ClaudeSessionEnd;
  isRemote: boolean;
  /** It ended because the person did not trust the folder. */
  refused?: boolean;
  onRetry: () => void;
}

/** What is there instead of the terminal, and what to do about it. */
export function ClaudeSessionEndCard({ end, isRemote, refused = false, onRetry }: ClaudeSessionEndCardProps) {
  const { t } = useTranslation("chat");
  const openMissingCliModal = useAppStore((s) => s.openMissingCliModal);
  const canInstall = useAppStore((s) => s.lastMissingCli !== null) && !isRemote;

  const text = ((): { pose: MascotPose; title: string; hint: ReactNode; retry: string } => {
    const retry = t("claude_try_again");
    switch (end.kind) {
      case "exited":
        if (refused) {
          return { pose: "idle", title: t("start_refused"), hint: "", retry: t("start_ask_again") };
        }
        return {
          pose: "idle",
          title: exitTitle(t, end),
          hint: t("claude_ended_hint"),
          retry: t("claude_restart"),
        };
      case "unshared":
        return {
          pose: "offline",
          title: t("claude_unshared_title"),
          hint: t("claude_unshared_hint"),
          retry,
        };
      case "old-peer":
        return {
          pose: "offline",
          title: t("claude_old_peer_title"),
          hint: t("claude_old_peer_hint"),
          retry,
        };
      case "signed-out":
        return {
          pose: "offline",
          title: t("sign_in_remote_title"),
          hint: <Trans t={t} i18nKey="sign_in_remote_hint" components={{ code: <code /> }} />,
          retry,
        };
      case "missing-cli":
        return {
          pose: "needs-you",
          title: t("claude_missing_title"),
          hint: isRemote ? t("claude_missing_hint_remote") : t("claude_missing_hint"),
          retry,
        };
      case "error":
      case "other-agent":
        return {
          pose: "offline",
          title: t("claude_error_title"),
          hint: end.kind === "error" ? end.message : "",
          retry,
        };
    }
  })();

  const installFirst = end.kind === "missing-cli" && canInstall;
  return (
    <div className={styles.end} role={end.kind === "exited" ? "status" : "alert"}>
      <Mascot pose={text.pose} size={64} />
      <h2 className={styles.endTitle}>{text.title}</h2>
      <p className={styles.endHint}>{text.hint}</p>
      <div className={styles.endActions}>
        {installFirst && (
          <Button variant="primary" onClick={openMissingCliModal}>
            {t("missing_cli_inline_link")}
          </Button>
        )}
        <Button variant={installFirst ? "secondary" : "primary"} onClick={onRetry}>
          {text.retry}
        </Button>
      </div>
    </div>
  );
}

export function exitTitle(
  t: ReturnType<typeof useTranslation<"chat">>["t"],
  { code, stoppedBy }: Extract<ClaudeSessionEnd, { kind: "exited" }>,
): string {
  if (stoppedBy) return t("claude_stopped_by", { name: anyPersonLabel(t, stoppedBy) });
  return code ? t("claude_ended_code", { code }) : t("claude_ended_title");
}
