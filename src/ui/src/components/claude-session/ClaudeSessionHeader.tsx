import { useEffect, type MouseEvent, type Ref } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { hasDangerousFlag } from "../../stores/slices/workspaceClaudeFlagsSlice";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import type { ClaudeSessionEnd, ClaudeSessionEntry } from "../../types/claudeSession";
import { DangerousFlagBadge } from "../chat/DangerousFlagBadge";
import { WorkspaceActions } from "../chat/WorkspaceActions";
import type { ClaudeView } from "../claude-chat/sessionView";
import { LeadLink } from "../lead/LeadLink";
import { SessionHeading, SessionPlaceText } from "../sessions/SessionHeading";
import { MachineChip } from "../machines/MachineChip";
import { PanelHeader } from "../shared/PanelHeader";
import { RightSidebarToggle, useOuterOwnsRightSidebarToggle } from "../shared/PanelToggles";
import { SignDot } from "../sessions/SessionDot";
import type { SessionSign } from "../sessions/sessionRowState";
import { Icon, SegmentedControl } from "../ui";
import { claudeNeedsYou, claudeStatusLabel, claudeStatusState } from "./claudeStatus";
import { Company } from "./Company";
import { HeaderButton } from "./HeaderButton";
import { RemoteControl } from "./RemoteControl";
import { agentName, useSessionAgent } from "./sessionAgent";
import styles from "./ClaudeSessionHeader.module.css";

interface ClaudeSessionHeaderProps {
  sessionId: string;
  workspaceId: string;
  /** Undefined while Claude isn't running, or isn't shared with us. */
  session: ClaudeSessionEntry | undefined;
  end: ClaudeSessionEnd | undefined;
  /** Null when there is only the terminal. */
  view: ClaudeView | null;
  onViewChange: (view: ClaudeView) => void;
  historyOpen: boolean;
  /** Someone with a smaller window decides how big the terminal is. */
  cramped: boolean;
  /** The list of sent messages: its element, and whether it shows. Null
   *  when the session's machine doesn't share it. */
  sent: { id: string; open: boolean } | null;
  sentButtonRef: Ref<HTMLButtonElement>;
  onSentChange: (open: boolean) => void;
}

/** A click up here doesn't take the keyboard from the message box or the
 *  terminal. */
function keepKeyboard(e: MouseEvent) {
  if (!(e.target instanceof Element && e.target.closest("input"))) e.preventDefault();
}

/** The one row above a session: which one it is, who is here, how to look at
 *  it. Its height never changes: that would resize Claude for everyone. */
export function ClaudeSessionHeader({
  sessionId,
  workspaceId,
  session,
  end,
  view,
  onViewChange,
  historyOpen,
  cramped,
  sent,
  sentButtonRef,
  onSentChange,
}: ClaudeSessionHeaderProps) {
  const { t } = useTranslation("chat");
  const chatSession = useAppStore((s) =>
    s.sessionsByWorkspace[workspaceId]?.find((c) => c.id === sessionId),
  );
  const agent = agentName(useSessionAgent(sessionId));
  const worktreePath = useAppStore(
    (s) => s.workspaces.find((w) => w.id === workspaceId)?.worktree_path ?? null,
  );
  const connectionId = useAppStore(
    (s) => s.workspaces.find((w) => w.id === workspaceId)?.remote_connection_id ?? null,
  );
  const outerOwnsToggle = useOuterOwnsRightSidebarToggle();
  const status = headerStatus(t, session, end);

  const left = (
    <div className={styles.left}>
      <div className={styles.status} role="status" title={status.label}>
        {status.sign && <SignDot sign={status.sign} />}
        <span className={status.quiet ? styles.unseen : styles.statusText}>{status.label}</span>
      </div>
      <LeadLink workspaceId={workspaceId} sessionId={sessionId} />
      <SessionHeading workspaceId={workspaceId} />
      {connectionId && <MachineChip connectionId={connectionId} />}
      <SessionPlaceText workspaceId={workspaceId} />
      {chatSession && <FlagBadge session={chatSession} />}
    </div>
  );

  const right = (
    <>
      {session && (
        <Company
          session={session}
          cramped={cramped && view !== "chat"}
          showLast={view !== "chat"}
          onShowSent={sent && (() => onSentChange(true))}
        />
      )}
      {session && session.connectionId === null && <RemoteControl session={session} />}
      {view && (
        <SegmentedControl
          aria-label={t("claude_view")}
          value={historyOpen ? "earlier" : view}
          onChange={(next) => next !== "earlier" && onViewChange(next)}
          size="sm"
          options={[
            { value: "chat", label: <Icon name="chat" />, tooltip: t("claude_view_chat") },
            { value: "terminal", label: <Icon name="terminal" />, tooltip: t("claude_view_terminal") },
          ]}
        />
      )}
      {sent && (
        <HeaderButton
          ref={sentButtonRef}
          icon="history"
          label={t("claude_history")}
          on={sent.open}
          aria-expanded={sent.open}
          aria-controls={sent.open ? sent.id : undefined}
          onClick={() => onSentChange(!sent.open)}
        />
      )}
      <WorkspaceActions worktreePath={worktreePath} />
      {!outerOwnsToggle && <RightSidebarToggle />}
    </>
  );

  return (
    <header
      className={styles.header}
      aria-label={t("claude_session_label", { agent })}
      onMouseDownCapture={keepKeyboard}
    >
      <PanelHeader left={left} right={right} />
    </header>
  );
}

function FlagBadge({ session }: { session: ChatSession }) {
  const { workspace_id } = session;
  const flags = useAppStore((s) => s.claudeFlagsByWorkspace[workspace_id]);
  const repoId = useAppStore((s) => s.workspaces.find((w) => w.id === workspace_id)?.repository_id);
  const load = useAppStore((s) => s.loadWorkspaceClaudeFlags);
  useEffect(() => {
    if (!flags && repoId) void load(workspace_id, repoId);
  }, [flags, repoId, workspace_id, load]);
  return <DangerousFlagBadge active={hasDangerousFlag(flags?.resolved ?? [])} />;
}

/** The same dots as in the lists, with the words beside them. */
function headerStatus(
  t: TFunction<"chat">,
  session: ClaudeSessionEntry | undefined,
  end: ClaudeSessionEnd | undefined,
): { sign: SessionSign | null; label: string; quiet?: boolean } {
  if (session) {
    const label = claudeStatusLabel(t, session);
    if (claudeNeedsYou(session.waiting)) return { sign: "needs-you", label };
    const state = claudeStatusState(session);
    if (state === "stopped") return { sign: "failed", label };
    if (state === "running") return { sign: "running", label };
    const { helpers = 0, commands = 0 } = session.in_background ?? {};
    if (helpers > 0) return { sign: "running", label: t("claude_bg_agents", { count: helpers }) };
    if (commands > 0) {
      return { sign: "background", label: t("claude_bg_commands", { count: commands }) };
    }
    // Finished or idle: the person sees it in the session itself.
    return { sign: null, label, quiet: true };
  }
  switch (end?.kind) {
    case undefined:
      return { sign: null, label: t("claude_status_starting") };
    case "exited":
      // Ending is normal. Only an exit code tells that something went wrong.
      return { sign: end.code ? "failed" : null, label: t("claude_status_ended") };
    case "unshared":
    case "old-peer":
      return { sign: null, label: t("claude_status_not_connected") };
    case "missing-cli":
    case "signed-out":
    case "error":
    case "other-agent":
      return { sign: "failed", label: t("claude_status_not_started") };
  }
}
