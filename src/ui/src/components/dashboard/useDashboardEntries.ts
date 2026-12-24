import { useEffect, useMemo } from "react";
import { usePacedStore } from "../../hooks/usePacedStore";
import { useAppStore } from "../../stores/useAppStore";
import { parseChatTimestamp } from "../../utils/parseChatTimestamp";
import { sessionsHaveLiveAgents } from "../../utils/liveAgentTasks";
import {
  attentionFlagsByWorkspace,
  cardStatus,
  deriveNeedsYou,
  STATUS_ORDER,
  type DashboardEntry,
  type NeedsYouItem,
} from "./dashboardModel";

const NO_FLAGS = { question: false, plan: false } as const;
const METRICS_REFRESH_MS = 30_000;

/**
 * The last-activity timestamp of every workspace, in `workspaces` order,
 * as one string. A primitive selector: the dashboard re-renders when an
 * ordering input changes, not on every streamed message.
 */
function selectLastUsedKey(s: {
  workspaces: readonly { id: string; created_at: string }[];
  lastMessages: Record<string, { created_at: string } | undefined>;
  claudeLastPrompts: Record<string, { sent_at_ms: number } | undefined>;
}): string {
  return s.workspaces
    .map((ws) => {
      const message = s.lastMessages[ws.id]?.created_at;
      const prompt = s.claudeLastPrompts[ws.id]?.sent_at_ms;
      const isLater = prompt !== undefined && !(parseChatTimestamp(message) > prompt);
      return isLater ? new Date(prompt).toISOString() : (message ?? ws.created_at);
    })
    .join("|");
}

/** When each workspace was last used: its last message, or its creation. */
export function useLastUsedById(): ReadonlyMap<string, string> {
  const workspaces = usePacedStore((s) => s.workspaces);
  const lastUsedKey = usePacedStore(selectLastUsedKey);
  return useMemo(() => {
    const stamps = lastUsedKey.split("|");
    return new Map(workspaces.map((ws, i) => [ws.id, stamps[i] ?? ws.created_at]));
  }, [workspaces, lastUsedKey]);
}

/** Ids of the active workspaces, sorted and comma-joined, whose changes and
 *  commits this also keeps fresh. */
export function useActiveWorkspaceIds(): string {
  const idsKey = usePacedStore((s) =>
    s.workspaces
      .filter((ws) => ws.status === "Active")
      .map((ws) => ws.id)
      .sort()
      .join(","),
  );
  const fetchWorkspaceMetricsBatch = useAppStore((s) => s.fetchWorkspaceMetricsBatch);
  useEffect(() => {
    const ids = idsKey ? idsKey.split(",") : [];
    fetchWorkspaceMetricsBatch(ids);
    const interval = setInterval(() => fetchWorkspaceMetricsBatch(ids), METRICS_REFRESH_MS);
    return () => clearInterval(interval);
  }, [idsKey, fetchWorkspaceMetricsBatch]);
  return idsKey;
}

/** The active workspaces of one project and what waits for an answer. */
export function useProjectEntries(
  repoId: string,
  lastUsedById: ReadonlyMap<string, string>,
): { entries: DashboardEntry[]; needsYou: NeedsYouItem[] } {
  const workspaces = usePacedStore((s) => s.workspaces);
  const repoName = usePacedStore((s) => s.repositories.find((r) => r.id === repoId)?.name ?? "");
  const agentQuestions = usePacedStore((s) => s.agentQuestions);
  const planApprovals = usePacedStore((s) => s.planApprovals);
  const agentApprovals = usePacedStore((s) => s.agentApprovals);
  const subagentControls = usePacedStore((s) => s.subagentControls);
  const unreadCompletions = usePacedStore((s) => s.unreadCompletions);
  const sessionsByWorkspace = usePacedStore((s) => s.sessionsByWorkspace);
  const liveAgentTasks = usePacedStore((s) => s.liveAgentTasks);
  const subagentRuns = usePacedStore((s) => s.subagentRuns);

  // The queue lists every pending item from the store's maps; the card
  // glyphs read the sessions' attention fields through the sidebar row's
  // rule, so a card never disagrees with its row.
  const input = useMemo(
    () => ({
      workspaces: workspaces.filter((ws) => ws.status === "Active"),
      sessionsByWorkspace,
      agentQuestions,
      agentApprovals,
      planApprovals,
      subagentControls,
    }),
    [workspaces, sessionsByWorkspace, agentQuestions, agentApprovals, planApprovals, subagentControls],
  );
  const needsYou = useMemo(() => deriveNeedsYou(input), [input]);
  const attention = useMemo(() => attentionFlagsByWorkspace(input), [input]);

  const entries = useMemo<DashboardEntry[]>(
    () =>
      input.workspaces
        .filter((ws) => ws.repository_id === repoId)
        .map((ws) => ({
          id: ws.id,
          name: ws.name,
          branch: ws.branch_name,
          repoId,
          repoName,
          status: cardStatus(
            ws.agent_status,
            attention.get(ws.id) ?? NO_FLAGS,
            unreadCompletions.has(ws.id),
            ws.sleeping,
            sessionsHaveLiveAgents(liveAgentTasks, sessionsByWorkspace[ws.id], subagentRuns),
          ),
          lastUsed: lastUsedById.get(ws.id) ?? ws.created_at,
        }))
        // Attention first, then running, then the rest; newest first within.
        .sort((a, b) => {
          const order = STATUS_ORDER.indexOf(a.status) - STATUS_ORDER.indexOf(b.status);
          return order !== 0 ? order : b.lastUsed.localeCompare(a.lastUsed);
        }),
    [input, repoId, repoName, attention, unreadCompletions, lastUsedById, liveAgentTasks, subagentRuns, sessionsByWorkspace],
  );

  return { entries, needsYou };
}
