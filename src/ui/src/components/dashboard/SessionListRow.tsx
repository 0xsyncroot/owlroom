import { memo, useMemo, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { SignDot } from "../sessions/SessionDot";
import { Button, Icon } from "../ui";
import { cx } from "../ui/cx";
import { usePacedStore } from "../../hooks/usePacedStore";
import { selectSessionAgent } from "../../stores/slices/sessionAgentsSlice";
import type { AppState } from "../../stores/useAppStore";
import { agentActionText, formatAgentAction } from "../../utils/agentLatestAction";
import { formatChurn, formatCost } from "../../utils/format";
import { clippedMarkdownPreview } from "../../utils/markdownPreview";
import { retryText, stepText } from "../claude-chat/now";
import { findModelInRegistry, type Model } from "../chat/modelRegistry";
import { agentName as holderLabel } from "../claude-session/sessionAgent";
import { useSessionSurface } from "../claude-session/useSessionSurface";
import { PrTag } from "../sidebar/PrTag";
import { MachineChip } from "../machines/MachineChip";
import { useDuration } from "./dashboardClock";
import { openRow } from "./openRow";
import { columnList, type SessionColumn } from "./sessionColumns";
import { rowSign, type SessionRow } from "./sessionRows";
import { agentName, needText, rowWord } from "./sessionText";
import styles from "./Sessions.module.css";

/** The context menu's own minimum width, plus a gap. */
const MENU_WIDTH = 224;

export const rowButtonId = (id: string) => `dashboard-session-${id}`;

/** The session's last message. The one stored for the workspace is from
 *  startup and belongs to the session on screen there. */
function selectLastMessage(row: SessionRow) {
  return (s: AppState) => {
    const own = row.sessionId ? s.lastMessages[row.sessionId] : undefined;
    if (own) return own;
    const selected = s.selectedSessionIdByWorkspaceId[row.workspaceId];
    return !row.sessionId || !selected || selected === row.sessionId
      ? s.lastMessages[row.workspaceId]
      : undefined;
  };
}

/** One line: what a session wants, does, or did last. */
function useLastActivity(row: SessionRow): string {
  const { t } = useTranslation("chat");
  const { t: tc } = useTranslation();
  const step = usePacedStore((s) =>
    row.state === "running" && row.sessionId ? s.claudeSessions[row.sessionId]?.step : undefined,
  );
  const retry = usePacedStore((s) =>
    row.state === "running" && row.sessionId ? s.claudeSessions[row.sessionId]?.retry : undefined,
  );
  const agent = usePacedStore((s) => holderLabel(selectSessionAgent(row.sessionId)(s)));
  const message = usePacedStore(useMemo(() => selectLastMessage(row), [row]));
  const activity = usePacedStore((s) =>
    row.state === "running" && row.sessionId ? s.toolActivities[row.sessionId]?.at(-1) : undefined,
  );
  const worktree = usePacedStore(
    (s) => s.workspaces.find((ws) => ws.id === row.workspaceId)?.worktree_path,
  );
  return useMemo(() => {
    if (row.need) return needText(t, row.need);
    if (row.problem) return row.problem;
    if (retry) return retryText(t, agent, retry);
    if (step) return stepText(t, step) + (step.more > 0 ? ` +${step.more}` : "");
    if (activity) return agentActionText(formatAgentAction(activity.toolName, activity.inputJson, worktree));
    const you = tc("dashboard_role_user");
    if (row.prompt) {
      const by = row.promptIsMine ? you : row.promptBy;
      return by ? `${by}: ${row.prompt}` : row.prompt;
    }
    if (!message) return "";
    const preview = clippedMarkdownPreview(message.content);
    return message.role === "User" ? `${you}: ${preview}` : preview;
  }, [row, agent, step, retry, activity, worktree, message, t, tc]);
}

export interface SessionListRowProps {
  row: SessionRow;
  /** What the list shows, from `columnsOf`. */
  columns: string;
  /** Of its folder, in USD. */
  cost: number | undefined;
  costTitle: string;
  /** Off when the list is grouped by project: its header says it. */
  showRepo: boolean;
  registry: readonly Model[];
  renaming: boolean;
  onMenu: (row: SessionRow, x: number, y: number) => void;
  /** Null when the name was left as it was. */
  onRenamed: (row: SessionRow, name: string | null) => void;
}

/**
 * One session. Reads its own message, tool call, pull request and changes
 * by id, so news about one session re-renders one row.
 */
export const SessionListRow = memo(function SessionListRow({
  row,
  columns,
  cost,
  costTitle,
  showRepo,
  registry,
  renaming,
  onMenu,
  onRenamed,
}: SessionListRowProps) {
  const { t } = useTranslation("dashboard");
  const { t: tWord } = useTranslation(["dashboard", "panel"]);
  const { t: tc } = useTranslation();
  const duration = useDuration(row.sinceMs, row.state === "running");
  // Loads the session's agent, which is only read when a session is opened.
  useSessionSurface(row.claude ? null : row.sessionId);
  const agent = usePacedStore((s) => agentName(row, s));
  const model = usePacedStore((s) => {
    const id = row.sessionId && !row.claude ? s.selectedModel[row.sessionId] : undefined;
    return id && row.sessionId
      ? findModelInRegistry(registry, id, s.selectedModelProvider[row.sessionId])?.label
      : undefined;
  });
  const summary = usePacedStore((s) => s.scmSummary[row.workspaceId]);
  const prNumber = usePacedStore((s) => s.scmDetails[row.workspaceId]?.pull_request?.number);
  const additions = usePacedStore((s) => s.workspaceMetrics[row.workspaceId]?.additions ?? 0);
  const deletions = usePacedStore((s) => s.workspaceMetrics[row.workspaceId]?.deletions ?? 0);
  const activity = useLastActivity(row);

  const state = rowWord(tWord, t, row);
  const sign = rowSign(row);
  // Nearly every session is Claude's: only the others say what they are.
  const other = agent && agent !== "Claude" ? agent : "";
  const names = row.people ? row.people.split(", ") : [];
  const people =
    names.length > 2 ? `${names.slice(0, 2).join(", ")} +${names.length - 2}` : row.people;

  const parts: Record<SessionColumn, () => ReactNode> = {
    state: () => (
      <span key="state" className={cx(styles.state, row.state === "needs-you" && styles.want)}>
        {sign ? <SignDot sign={sign} /> : <span className={styles.noSign} />}
        <span className={styles.ellipsis} title={state}>
          {state}
        </span>
      </span>
    ),
    name: () => (
      <span key="name" className={styles.session}>
        {renaming ? (
          <RenameInput row={row} onRenamed={onRenamed} />
        ) : (
          <button
            type="button"
            id={rowButtonId(row.id)}
            className={cx(styles.nameButton, !row.named && styles.unnamed)}
            title={[row.name, [agent, model].filter(Boolean).join(" · ")].filter(Boolean).join("\n")}
            aria-label={t("row_aria", { name: row.name, state, workspace: row.repoName })}
          >
            {row.name}
          </button>
        )}
        {other && <span className={styles.agent}>{other}</span>}
      </span>
    ),
    activity: () => (
      <span
        key="activity"
        className={cx(styles.activity, row.need && styles.want)}
        title={activity || undefined}
      >
        {activity}
      </span>
    ),
    company: () => (
      <span key="company" className={styles.company}>
        {(people || row.shared) && (
          <span
            className={styles.companyPart}
            title={
              row.lastSender
                ? t("people_last_sent", { people: row.people, name: row.lastSender })
                : row.people || undefined
            }
          >
            <Icon name="remote" size={12} />
            <span className={styles.ellipsis}>{people || t("shared")}</span>
          </span>
        )}
        {row.connectionId !== null && <MachineChip connectionId={row.connectionId} />}
      </span>
    ),
    where: () => {
      const where = [showRepo && row.repoName, row.branch].filter(Boolean).join(" / ");
      return (
        <span key="where" className={styles.where} title={where || undefined}>
          {showRepo && row.repoName}
          {showRepo && row.repoName && row.branch && " / "}
          {row.branch && <span className={styles.branch}>{row.branch}</span>}
        </span>
      );
    },
    changes: () => (
      <span key="changes" className={styles.changes}>
        {(additions > 0 || deletions > 0) && (
          <span title={tc("metrics_lines_added_removed")}>
            {additions > 0 && <span className={styles.added}>{formatChurn(additions, "added")}</span>}
            {additions > 0 && deletions > 0 && " "}
            {deletions > 0 && <span className={styles.removed}>{formatChurn(deletions, "removed")}</span>}
          </span>
        )}
      </span>
    ),
    pr: () => (
      <span key="pr" className={styles.changes}>
        <PrTag summary={summary} number={prNumber} />
      </span>
    ),
    time: () => (
      <span key="time" className={styles.figure} title={duration && row.need ? t("waited", { time: duration }) : undefined}>
        {duration ?? (row.sinceMs === null ? "" : "<1m")}
      </span>
    ),
    cost: () => (
      <span key="cost" className={styles.figure} title={cost === undefined ? undefined : costTitle}>
        {cost !== undefined && formatCost(cost)}
      </span>
    ),
    menu: () => (
      <Button
        key="menu"
        size="sm"
        variant="ghost"
        className={styles.menuButton}
        aria-label={t("row_menu_aria", { name: row.name })}
        aria-haspopup="menu"
        icon={<Icon name="more" size={14} />}
        onClick={(e) => {
          e.stopPropagation();
          const box = e.currentTarget.getBoundingClientRect();
          // Beside the button: near the window's end the menu moves up, and
          // must not put Stop under the pointer.
          onMenu(row, box.left - MENU_WIDTH, box.top);
        }}
      />
    ),
  };

  return (
    // The name is the control; the row only widens its target for a mouse.
    <li
      className={styles.row}
      onClick={() => openRow(row)}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu(row, e.clientX, e.clientY);
      }}
    >
      {columnList(columns).map((column) => parts[column]())}
    </li>
  );
});

function RenameInput({ row, onRenamed }: Pick<SessionListRowProps, "row" | "onRenamed">) {
  const { t } = useTranslation("chat");
  const [draft, setDraft] = useState(row.name);
  // Enter and Escape take the field away, which can blur it once more.
  const settled = useRef(false);
  const settle = (name: string | null) => {
    if (settled.current) return;
    settled.current = true;
    onRenamed(row, name);
  };
  return (
    <input
      className={styles.renameInput}
      value={draft}
      autoFocus
      aria-label={t("tab_rename_aria", { name: row.name })}
      onFocus={(e) => e.currentTarget.select()}
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.stopPropagation()}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => settle(draft.trim() || null)}
      onKeyDown={(e) => {
        if (e.nativeEvent.isComposing) return;
        if (e.key === "Enter") settle(draft.trim() || null);
        else if (e.key === "Escape") {
          e.stopPropagation();
          settle(null);
        }
      }}
    />
  );
}
