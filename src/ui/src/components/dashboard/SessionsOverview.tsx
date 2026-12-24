import { memo, useMemo } from "react";
import { usePacedStore } from "../../hooks/usePacedStore";
import { useAppStore } from "../../stores/useAppStore";
import { useModelRegistry } from "../chat/useModelRegistry";
import { FactoriesTile } from "../factory/dashboard/FactoriesTile";
import { groupSessions } from "../sessions/sessionGroup";
import { sessionName } from "../sessions/sessionName";
import type { Workspace } from "../../types/workspace";
import { CountRow } from "./CountRow";
import { DashboardHeader } from "./DashboardHeader";
import { dashboardMascotPose, type DashboardEntry } from "./dashboardModel";
import { SessionList } from "./SessionList";
import { countSessions } from "./sessionRows";
import { UsageSection } from "./UsageSection";
import { useWorkspaceCosts } from "./useDashboardData";
import { useSessionRows } from "./useSessionRows";

// They read the store themselves and take nothing from the rows.
const Below = memo(function Below() {
  return (
    <UsageSection>
      <FactoriesTile />
    </UsageSection>
  );
});

interface SessionsOverviewProps {
  /** Active workspaces, comma-joined. */
  workspaceIds: string;
  lastUsedById: ReadonlyMap<string, string>;
  /** Omit to hide the button. */
  onNewWorkspace?: () => void;
  creating: boolean;
}

/**
 * The dashboard's body, in the order it is read: how many sessions are
 * open, what they do, whoever needs you first, and what it cost. All of it
 * fits the window; the list of sessions scrolls by itself.
 */
export function SessionsOverview({
  workspaceIds,
  lastUsedById,
  onNewWorkspace,
  creating,
}: SessionsOverviewProps) {
  const rows = useSessionRows();
  const workspaces = usePacedStore((s) => s.workspaces);
  const repositories = useAppStore((s) => s.repositories);
  const range = useAppStore((s) => s.dashboardRange);
  const selectWorkspace = useAppStore((s) => s.selectWorkspace);
  const registry = useModelRegistry();
  const costs = useWorkspaceCosts(workspaceIds, range);

  const counts = useMemo(() => countSessions(rows), [rows]);
  const repoOrder = useMemo(() => repositories.map((r) => r.id), [repositories]);
  const quiet = useMemo<DashboardEntry[]>(() => {
    const withRow = new Set(rows.map((row) => row.workspaceId));
    const repoNames = new Map(repositories.map((r) => [r.id, r.name]));
    const { sessionsByWorkspace } = useAppStore.getState();
    const nameOf = (ws: Workspace) => {
      const { main } = groupSessions(sessionsByWorkspace[ws.id]);
      return sessionName(main, ws, main?.id);
    };
    return workspaces
      .filter((ws) => ws.status === "Active" && !withRow.has(ws.id))
      .map((ws) => ({
        id: ws.id,
        name: nameOf(ws),
        branch: ws.branch_name,
        repoId: ws.repository_id,
        repoName: repoNames.get(ws.repository_id) ?? "",
        status: ws.sleeping ? ("sleeping" as const) : ("idle" as const),
        lastUsed: lastUsedById.get(ws.id) ?? ws.created_at,
      }))
      // Time stamps sort as plain text.
      .sort((a, b) => (a.lastUsed < b.lastUsed ? 1 : a.lastUsed > b.lastUsed ? -1 : 0));
  }, [workspaces, repositories, rows, lastUsedById]);

  return (
    <>
      <DashboardHeader
        runningCount={counts.running}
        needYouCount={counts["needs-you"]}
        mascot={dashboardMascotPose(counts)}
        onNewWorkspace={onNewWorkspace}
        newWorkspaceDisabled={creating}
      />
      <CountRow counts={counts} />
      <SessionList
        rows={rows}
        quiet={quiet}
        repoOrder={repoOrder}
        costs={costs}
        registry={registry}
        onOpenWorkspace={selectWorkspace}
        onNewWorkspace={creating ? undefined : onNewWorkspace}
      />
      <Below />
    </>
  );
}
