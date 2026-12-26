import { useState } from "react";
import { usePacedStore } from "../../hooks/usePacedStore";
import type { AppState } from "../../stores/useAppStore";
import { sessionHasLiveAgents } from "../../utils/liveAgentTasks";
import { parseChatTimestamp } from "../../utils/parseChatTimestamp";
import { ownViewerId } from "../claude-session/people";
import { buildSessionRows, reuseRows, type SessionRow } from "./sessionRows";

/** The parts of the store the rows are built from. */
const INPUTS = [
  "workspaces",
  "repositories",
  "remoteConnections",
  "sessionsByWorkspace",
  "selectedSessionIdByWorkspaceId",
  "claudeSessions",
  "claudeSessionEnds",
  "sessionHolders",
  "claudeTagged",
  "claudeSeenDone",
  "coworkIdentity",
  "claudeViewerIds",
  "claudeFirstPrompts",
  "agentQuestions",
  "agentApprovals",
  "planApprovals",
  "subagentControls",
  "liveAgentTasks",
  "subagentRuns",
  "unreadCompletions",
  "promptStartTime",
  "lastMessages",
] as const satisfies readonly (keyof AppState)[];

function buildFromStore(s: AppState): SessionRow[] {
  const repos = new Map(s.repositories.map((r) => [r.id, r.name]));
  const machines = new Map(s.remoteConnections.map((c) => [c.id, c.name]));
  const finishedAt: Record<string, number> = {};
  for (const id of s.unreadCompletions) {
    const at = parseChatTimestamp(s.lastMessages[id]?.created_at ?? "");
    if (Number.isFinite(at)) finishedAt[id] = at;
  }
  return buildSessionRows({
    workspaces: s.workspaces.filter((ws) => ws.status === "Active"),
    repoName: (id) => repos.get(id) ?? "",
    machineName: (id) => machines.get(id) ?? "",
    sessionsByWorkspace: s.sessionsByWorkspace,
    selectedSessionIds: s.selectedSessionIdByWorkspaceId,
    claudeSessions: s.claudeSessions,
    claudeFirstPrompts: s.claudeFirstPrompts,
    claudeSessionEnds: s.claudeSessionEnds,
    sessionHolders: s.sessionHolders,
    claudeTagged: s.claudeTagged,
    claudeSeenDone: s.claudeSeenDone,
    me: s.coworkIdentity && {
      name: s.coworkIdentity.name || s.coworkIdentity.machine_name,
      role: s.coworkIdentity.role,
    },
    ownViewerId: (entry) => ownViewerId(s, entry),
    agentQuestions: s.agentQuestions,
    agentApprovals: s.agentApprovals,
    planApprovals: s.planApprovals,
    subagentControls: s.subagentControls,
    hasLiveAgents: (id) => sessionHasLiveAgents(s, id),
    unreadCompletions: s.unreadCompletions,
    promptStartTime: s.promptStartTime,
    finishedAt,
  });
}

/** Rebuilds the rows only when one of their inputs changed, and returns the
 *  same array when no row did: streaming text never reaches the list. */
function createRowsSelector(): (s: AppState) => SessionRow[] {
  let seen: AppState | null = null;
  let rows: SessionRow[] = [];
  return (s) => {
    const last = seen;
    if (last && INPUTS.every((key) => last[key] === s[key])) return rows;
    seen = s;
    const next = reuseRows(rows, buildFromStore(s));
    if (next.length !== rows.length || next.some((row, i) => row !== rows[i])) rows = next;
    return rows;
  };
}

export function useSessionRows(): SessionRow[] {
  const [select] = useState(createRowsSelector);
  return usePacedStore(select);
}
