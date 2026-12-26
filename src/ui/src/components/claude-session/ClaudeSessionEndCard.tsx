import type { ReactNode } from "react";
import type { TFunction } from "i18next";
import { Trans, useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeSessionEnd, SessionAgent } from "../../types/claudeSession";
import { Button, Mascot, type MascotPose } from "../ui";
import { anyPersonLabel } from "./people";
import { LastLines } from "./LastLines";
import { agentName } from "./sessionAgent";
import styles from "./ClaudeSession.module.css";

interface ClaudeSessionEndCardProps {
  end: ClaudeSessionEnd;
  isRemote: boolean;
  /** It ended because the person did not trust the folder. */
  refused?: boolean;
  onRetry: () => void;
  /** Who should have the session, or had it. */
  agent?: SessionAgent;
  /** Go on with Claude instead, when it is another one. */
  onBackToClaude?: (() => void) | null;
}

/** What is there instead of the terminal, and what to do about it. */
export function ClaudeSessionEndCard({
  end,
  isRemote,
  refused = false,
  onRetry,
  agent: holder = "claude",
  onBackToClaude = null,
}: ClaudeSessionEndCardProps) {
  const { t } = useTranslation("chat");
  const openMissingCliModal = useAppStore((s) => s.openMissingCliModal);
  const canInstall = useAppStore((s) => s.lastMissingCli !== null) && !isRemote;

  const agent = agentName(holder);
  const text = ((): { pose: MascotPose; title: string; hint: ReactNode; retry: string } => {
    const retry = t("claude_try_again");
    switch (end.kind) {
      case "exited":
        if (refused) {
          return { pose: "idle", title: t("start_refused"), hint: "", retry: t("start_ask_again") };
        }
        return {
          pose: "idle",
          title: exitTitle(t, end, holder),
          hint:
            exitDetail(t, end, holder) ??
            (end.lastLines ? "" : onBackToClaude ? backHint(t) : t("claude_ended_hint")),
          retry: onBackToClaude ? retry : t("claude_restart"),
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
          title: t("claude_missing_title", { agent }),
          hint: isRemote ? t("claude_missing_hint_remote") : t("claude_missing_hint"),
          retry,
        };
      case "error":
      case "other-agent":
        return {
          pose: "offline",
          title: t("claude_error_title", { agent }),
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
      {end.kind === "exited" && end.lastLines && <LastLines text={end.lastLines} />}
      <div className={styles.endActions}>
        {installFirst && (
          <Button variant="primary" onClick={openMissingCliModal}>
            {t("missing_cli_inline_link")}
          </Button>
        )}
        <Button variant={installFirst ? "secondary" : "primary"} onClick={onRetry}>
          {text.retry}
        </Button>
        {onBackToClaude && (
          <Button onClick={onBackToClaude}>{t("agent_back", { agent: agentName("claude") })}</Button>
        )}
      </div>
    </div>
  );
}

type Exit = Extract<ClaudeSessionEnd, { kind: "exited" }>;

export function exitTitle(
  t: TFunction<"chat">,
  { code, stoppedBy, lastLines }: Exit,
  agent: SessionAgent = "claude",
): string {
  if (lastLines) return t("claude_error_title", { agent: agentName(agent) });
  if (agent !== "claude") return t("agent_ended", { agent: agentName(agent) });
  if (stoppedBy) return t("claude_stopped_by", { name: anyPersonLabel(t, stoppedBy) });
  return code ? t("claude_ended_code", { code }) : t("claude_ended_title");
}

/** What to do about it: the names of the two buttons beside it. */
export function backHint(t: TFunction<"chat">): string {
  return t("agent_ended_hint", { agent: agentName("claude") });
}

/** Why another agent than Claude ended, below the title that says who. */
export function exitDetail(t: TFunction<"chat">, { code, stoppedBy, lastLines }: Exit, agent: SessionAgent): string | null {
  if (agent === "claude" || lastLines) return null;
  if (stoppedBy) return t("claude_stopped_by", { name: anyPersonLabel(t, stoppedBy) });
  return code ? t("agent_exit_code", { code }) : null;
}
