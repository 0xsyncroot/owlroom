import { useCallback, useMemo, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { usePacedStore } from "../../hooks/usePacedStore";
import { useAppStore } from "../../stores/useAppStore";
import type { Repository } from "../../types/repository";
import { cx } from "../ui/cx";
import { PanelHeader } from "../shared/PanelHeader";
import { RightSidebarToggle } from "../shared/PanelToggles";
import { BoundedScrollPane } from "../shared/BoundedScrollPane";
import { FactoriesTile } from "../factory/dashboard/FactoriesTile";
import { WelcomeEmptyState } from "./WelcomeEmptyState";
import { useCreateWorkspace } from "../../hooks/useCreateWorkspace";
import { DashboardHeader } from "../dashboard/DashboardHeader";
import { SessionsOverview } from "../dashboard/SessionsOverview";
import { UsageSection } from "../dashboard/UsageSection";
import {
  useActiveWorkspaceIds,
  useLastUsedById,
  useProjectEntries,
} from "../dashboard/useDashboardEntries";
import { ProjectPage } from "./lazyPages";
import styles from "./Dashboard.module.css";
import viewStyles from "../dashboard/DashboardView.module.css";

export function Dashboard() {
  const { t } = useTranslation();
  const repositories = useAppStore((s) => s.repositories);
  const workspaces = usePacedStore((s) => s.workspaces);
  const selectedRepositoryId = useAppStore((s) => s.selectedRepositoryId);
  const openModal = useAppStore((s) => s.openModal);
  const addToast = useAppStore((s) => s.addToast);
  const lastUsedById = useLastUsedById();
  const workspaceIds = useActiveWorkspaceIds();
  const { create: createWorkspaceForRepo, creating } = useCreateWorkspace();

  // Repo IDs ranked by most-recent activity (last message anywhere in any workspace
  // for that repo). Drives which project the welcome screen highlights as the
  // suggested target for the primary CTA.
  const recentRepoIds = useMemo(() => {
    const lastUsedByRepo = new Map<string, string>();
    for (const ws of workspaces) {
      const ts = lastUsedById.get(ws.id) ?? ws.created_at;
      const cur = lastUsedByRepo.get(ws.repository_id);
      if (!cur || ts > cur) lastUsedByRepo.set(ws.repository_id, ts);
    }
    return [...lastUsedByRepo.entries()]
      .sort((a, b) => b[1].localeCompare(a[1]))
      .map(([repoId]) => repoId);
  }, [workspaces, lastUsedById]);

  const localRepositories = useMemo(
    () => repositories.filter((r) => !r.remote_connection_id),
    [repositories],
  );

  // "New workspace" in the header targets the most recently used local
  // project, the same one the welcome card suggests.
  const newWorkspaceRepoId = useMemo(() => {
    const local = new Set(localRepositories.map((r) => r.id));
    return recentRepoIds.find((id) => local.has(id)) ?? localRepositories[0]?.id ?? null;
  }, [recentRepoIds, localRepositories]);

  const handleCreateForRepo = useCallback(
    async (repoId: string) => {
      try {
        await createWorkspaceForRepo(repoId);
      } catch (e) {
        addToast(t("dashboard_create_failed", { error: e instanceof Error ? e.message : String(e) }));
      }
    },
    [createWorkspaceForRepo, addToast, t],
  );

  const handleNewWorkspace = useCallback(() => {
    if (newWorkspaceRepoId) void handleCreateForRepo(newWorkspaceRepoId);
  }, [newWorkspaceRepoId, handleCreateForRepo]);

  const handleAddRepository = useCallback(() => {
    openModal("addRepo");
  }, [openModal]);

  // Project-scoped view: a single repo "selected" (via Cmd+N or repo-header
  // click) replaces the global Dashboard with that project's slice.
  const scopedRepo = useMemo(
    () => (selectedRepositoryId ? repositories.find((r) => r.id === selectedRepositoryId) : undefined),
    [selectedRepositoryId, repositories],
  );

  if (scopedRepo) {
    return (
      <Frame>
        <ScopedProject
          key={scopedRepo.id}
          repo={scopedRepo}
          lastUsedById={lastUsedById}
          creating={creating}
          onCreateWorkspace={handleCreateForRepo}
          onAddRepository={handleAddRepository}
        />
      </Frame>
    );
  }

  return (
    <Frame>
      <div className={cx(viewStyles.body, viewStyles.overview)}>
        {workspaceIds === "" ? (
          <>
            {/* No button here: the welcome card below holds the primary. */}
            <DashboardHeader runningCount={0} needYouCount={0} />
            <WelcomeEmptyState
              repositories={localRepositories}
              recentRepoIds={recentRepoIds}
              onCreateWorkspace={handleCreateForRepo}
              onAddRepository={handleAddRepository}
              creating={creating}
            />
            <UsageSection>
              <FactoriesTile />
            </UsageSection>
          </>
        ) : (
          <SessionsOverview
            workspaceIds={workspaceIds}
            lastUsedById={lastUsedById}
            onNewWorkspace={newWorkspaceRepoId ? handleNewWorkspace : undefined}
            creating={creating}
          />
        )}
      </div>
    </Frame>
  );
}

/** The panel row and the scroll area. The row stays for the panel toggles
 *  and the window-drag region; the title is the page's own h1. */
function Frame({ children }: { children: ReactNode }) {
  return (
    <div className={styles.dashboard}>
      <PanelHeader left={null} right={<RightSidebarToggle />} />
      <BoundedScrollPane className={styles.scrollBody}>{children}</BoundedScrollPane>
    </div>
  );
}

interface ScopedProjectProps {
  repo: Repository;
  lastUsedById: ReadonlyMap<string, string>;
  creating: boolean;
  onCreateWorkspace: (repoId: string) => Promise<void>;
  onAddRepository: () => void;
}

function ScopedProject({ repo, lastUsedById, ...page }: ScopedProjectProps) {
  const selectWorkspace = useAppStore((s) => s.selectWorkspace);
  const { entries, needsYou } = useProjectEntries(repo.id, lastUsedById);
  return (
    <ProjectPage
      {...page}
      repo={repo}
      entries={entries}
      needsYou={needsYou}
      onOpenWorkspace={selectWorkspace}
    />
  );
}
