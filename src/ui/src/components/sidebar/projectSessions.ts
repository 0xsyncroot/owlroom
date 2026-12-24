import type { AppState } from "../../stores/useAppStore";
import { isAgentBusy } from "../../utils/agentStatus";

type Known = Pick<AppState, "workspaces" | "sessionsByWorkspace">;
interface Counts {
  open: number;
  running: number;
}

const NONE: Counts = { open: 0, running: 0 };

function countAll({ workspaces, sessionsByWorkspace }: Known): Map<string, Counts> {
  const all = new Map<string, Counts>();
  for (const ws of workspaces) {
    if (ws.status !== "Active") continue;
    const counts = all.get(ws.repository_id) ?? { ...NONE };
    all.set(ws.repository_id, counts);
    const sessions = (sessionsByWorkspace[ws.id] ?? []).filter((c) => c.status === "Active");
    counts.open += Math.max(sessions.length, 1);
    const busy = sessions.filter((c) => isAgentBusy(c.agent_status)).length;
    counts.running += Math.max(busy, isAgentBusy(ws.agent_status) ? 1 : 0);
  }
  return all;
}

/** Every project asks for its own: they are counted together, once. */
let last: (Known & { all: Map<string, Counts> }) | null = null;

/** The open sessions of a project. A row whose sessions aren't loaded yet
 *  counts as the one it shows. */
export function projectSessions({ workspaces, sessionsByWorkspace }: Known, repositoryId: string): Counts {
  if (last?.workspaces !== workspaces || last.sessionsByWorkspace !== sessionsByWorkspace) {
    const known = { workspaces, sessionsByWorkspace };
    last = { ...known, all: countAll(known) };
  }
  return last.all.get(repositoryId) ?? NONE;
}
