import { memo } from "react";
import { useTranslation } from "react-i18next";
import { AgentStatus, Icon, Surface } from "../ui";
import { usePacedStore } from "../../hooks/usePacedStore";
import type { AgentStatusState } from "../../utils/agentStatusState";
import { sessionNameIn } from "../sessions/sessionName";
import { PrTag } from "../sidebar/PrTag";
import { RepoIcon } from "../shared/RepoIcon";
import { MicroStats } from "../metrics";
import { findModelInRegistry, type Model } from "../chat/modelRegistry";
import { useWorkspaceElapsedSeconds } from "../../hooks/useWorkspaceElapsedSeconds";
import { formatCost, formatElapsedCompact } from "../../utils/format";
import { useLastSaid } from "./useLastSaid";
import styles from "./DashboardView.module.css";

const STATE_KEY = {
  running: "agent_status_running",
  "needs-you": "agent_status_needs_you",
  plan: "agent_status_plan",
  done: "agent_status_done",
  stopped: "agent_status_stopped",
  idle: "agent_status_idle",
  sleeping: "agent_status_sleeping",
} as const satisfies Record<AgentStatusState, string>;

const STATE_CLASS: Record<AgentStatusState, string> = {
  running: styles.stateRunning,
  "needs-you": styles.stateAsk,
  plan: styles.statePlan,
  done: styles.stateDone,
  stopped: styles.stateStopped,
  idle: styles.stateIdle,
  sleeping: styles.stateSleeping,
};

interface WorkspaceCardProps {
  workspaceId: string;
  status: AgentStatusState;
  /** Show the project in the branch line (off when grouped by project). */
  showRepo: boolean;
  /** USD for the selected range; undefined hides the figure. */
  cost: number | undefined;
  costTitle: string;
  registry: readonly Model[];
  onOpen: (workspaceId: string) => void;
}

/**
 * A workspace on the dashboard. Selects its own workspace, last message,
 * PR summary and model by id, so a message streaming into one workspace
 * re-renders only its card. Running cards get the pulse, not a border.
 */
export const WorkspaceCard = memo(function WorkspaceCard({
  workspaceId,
  status,
  showRepo,
  cost,
  costTitle,
  registry,
  onOpen,
}: WorkspaceCardProps) {
  const { t } = useTranslation();
  const { t: td } = useTranslation("dashboard");
  const ws = usePacedStore((s) => s.workspaces.find((w) => w.id === workspaceId));
  const repo = usePacedStore((s) =>
    ws ? s.repositories.find((r) => r.id === ws.repository_id) : undefined,
  );
  const baseBranch = usePacedStore((s) => (ws ? s.defaultBranches[ws.repository_id] : undefined));
  const remoteName = usePacedStore((s) =>
    ws?.remote_connection_id
      ? s.remoteConnections.find((c) => c.id === ws.remote_connection_id)?.name
      : undefined,
  );
  const said = useLastSaid(workspaceId);
  const summary = usePacedStore((s) => s.scmSummary[workspaceId]);
  const prNumber = usePacedStore((s) => s.scmDetails[workspaceId]?.pull_request?.number);
  const modelId = usePacedStore((s) => {
    const sessionId = s.selectedSessionIdByWorkspaceId[workspaceId];
    return sessionId ? s.selectedModel[sessionId] : undefined;
  });
  const providerId = usePacedStore((s) => {
    const sessionId = s.selectedSessionIdByWorkspaceId[workspaceId];
    return sessionId ? s.selectedModelProvider[sessionId] : undefined;
  });
  const running = status === "running";
  const name = usePacedStore((s) => sessionNameIn(s, workspaceId, null));
  const elapsed = useWorkspaceElapsedSeconds(workspaceId, running);

  if (!ws) return null;

  // The PR tag shows only at rest, as before.
  const showPr = !(status === "running" || status === "needs-you" || status === "plan" || status === "done");
  const stateWord = t(STATE_KEY[status]);
  const modelLabel = modelId ? findModelInRegistry(registry, modelId, providerId)?.label : undefined;

  return (
    <Surface
      as="button"
      level={2}
      // SurfaceProps takes HTMLAttributes, so no `type`; the card is never
      // inside a form, where the default "submit" would matter.
      className={styles.card}
      onClick={() => onOpen(ws.id)}
    >
      <span className={styles.cardHeader}>
        <AgentStatus state={status} decorative />
        <span className={styles.cardName}>{name}</span>
        {showPr && <PrTag summary={summary} number={prNumber} className={styles.cardPr} />}
        <span className={`${styles.cardState} ${STATE_CLASS[status]}`}>
          {running
            ? td("card_state_elapsed", {
                state: stateWord,
                elapsed: formatElapsedCompact(elapsed),
              })
            : stateWord}
        </span>
      </span>
      <span className={styles.cardSub}>
        {showRepo && (
          <>
            {repo?.icon && <RepoIcon icon={repo.icon} size={12} className={styles.cardRepoIcon} />}
            <span className={styles.cardRepo}>{repo?.name ?? t("dashboard_unknown_repo")}</span>
            <span className={styles.cardSep}>·</span>
          </>
        )}
        <span className={styles.cardBranch}>{ws.branch_name}</span>
        {baseBranch && (
          <>
            <span className={styles.cardSep}>{">"}</span>
            <span className={styles.cardBase}>{baseBranch.replace(/^origin\//, "")}</span>
          </>
        )}
        {remoteName && (
          <span className={styles.remoteBadge}>
            <Icon name="web" size={12} />
            {remoteName}
          </span>
        )}
      </span>
      {said ? (
        <span className={styles.cardLast}>
          {said.by && <span className={styles.cardRole}>{said.by}:</span>} {said.text}
        </span>
      ) : (
        // Another machine tells only about sessions that run.
        !ws.remote_connection_id && (
          <span className={styles.cardLastEmpty}>{t("dashboard_no_messages")}</span>
        )
      )}
      <span className={styles.cardFooter}>
        <MicroStats workspaceId={ws.id} label={td("card_micro_all_time")} />
        {modelLabel && <span className={styles.cardModel}>{modelLabel}</span>}
        {cost !== undefined && (
          <span className={styles.cardCost} title={costTitle}>
            {formatCost(cost)}
          </span>
        )}
      </span>
    </Surface>
  );
});
