import { memo, useCallback, useContext } from "react";
import { useTranslation } from "react-i18next";
import { usePacedStore } from "../../hooks/usePacedStore";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import type { Repository } from "../../types/repository";
import { ProjectMarks } from "../human-team/SessionMarks";
import { LevelsAbove } from "../machines/levels";
import { wslSystem } from "../right-sidebar/overview/overviewModel";
import { mayOpenSessions } from "../sessions/mayOpenSessions";
import { projectSignal } from "../sessions/sessionRowState";
import { SignalDot } from "../sessions/SessionDot";
import { RepoIcon } from "../shared/RepoIcon";
import { Icon } from "../ui";
import { JumpShortcutBadge } from "./JumpShortcutBadge";
import { openRowMenuAt } from "./openRowMenu";
import { projectSessions } from "./projectSessions";
import { RowButtons } from "./RowButtons";
import styles from "./Sidebar.module.css";
import { createProjectSession } from "./workspaceActions";

/** A project's row: its name, what is going on inside, and "+" for a new
 *  session in its folder. */
export const ProjectHeader = memo(function ProjectHeader({
  repo,
  collapsed,
  selected = false,
  jumpNumber,
  jumpTooltip,
  onOpen,
}: {
  repo: Repository;
  collapsed: boolean;
  selected?: boolean;
  jumpNumber?: number | null;
  jumpTooltip?: string;
  onOpen: (repoId: string) => void;
}) {
  const { t } = useTranslation("sidebar");
  const below = useContext(LevelsAbove);
  const toggle = useAppStore((s) => s.toggleRepoCollapsed);
  const openModal = useAppStore((s) => s.openModal);
  const menuOpen = useAppStore((s) => s.rowMenu?.kind === "project" && s.rowMenu.repoId === repo.id);
  const remote = !!repo.remote_connection_id;
  const usable = remote || repo.path_valid;
  const mayAdd = useAppStore((s) => mayOpenSessions(s, repo.remote_connection_id));
  const signal = useCallback((s: AppState) => projectSignal(s, repo.id), [repo.id]);
  const target = { repoId: repo.id, repoName: repo.name };
  const wsl = wslSystem(repo.path);

  return (
    <div
      role="treeitem"
      aria-level={1 + below}
      aria-selected={selected}
      aria-expanded={!collapsed}
      tabIndex={-1}
      data-sidebar-row=""
      data-menu-open={menuOpen || undefined}
      data-tooltip={jumpTooltip}
      data-tooltip-placement="bottom"
      className={`${styles.repoHeader} ${remote ? styles.remoteRepoHeader : ""} ${selected ? styles.repoHeaderSelected : ""}`}
      onClick={() => onOpen(repo.id)}
      onContextMenu={(e) => openRowMenuAt(e, { kind: "project", repoId: repo.id })}
    >
      <span className={styles.repoName} title={t("project_tooltip", { path: repo.path })}>
        <span className={styles.repoTitle}>{repo.name}</span>
        {wsl && (
          <span className={styles.repoIcon} role="img" aria-label={wsl} title={wsl}>
            <Icon name="terminal" size={14} />
          </span>
        )}
        {repo.icon && (
          <span className={styles.repoIcon}>
            <RepoIcon icon={repo.icon} />
          </span>
        )}
        <button
          type="button"
          className={styles.chevron}
          data-row-fold=""
          onClick={(e) => {
            e.stopPropagation();
            toggle(repo.id);
          }}
          aria-label={t(collapsed ? "expand_repo_aria" : "collapse_repo_aria", { name: repo.name })}
          aria-expanded={!collapsed}
        >
          <Icon name={collapsed ? "chevron-right" : "chevron-down"} size={14} />
        </button>
        {collapsed && <SessionCount repositoryId={repo.id} />}
      </span>
      <ProjectMarks repoId={repo.id} />
      {!usable && <span className={styles.invalidBadge}>!</span>}
      {!usable && (
        <>
          <button
            type="button"
            className={styles.iconBtn}
            onClick={(e) => {
              e.stopPropagation();
              openModal("relinkRepo", target);
            }}
            title={t("relink")}
            aria-label={t("relink")}
          >
            <Icon name="link" size={14} />
          </button>
          <button
            type="button"
            className={styles.iconBtn}
            onClick={(e) => {
              e.stopPropagation();
              openModal("removeRepo", target);
            }}
            title={t("remove")}
            aria-label={t("remove")}
          >
            <Icon name="close" size={14} />
          </button>
        </>
      )}
      {/* Its open sessions show their own. */}
      {collapsed && (
        <span className={styles.rowSign}>
          <SignalDot select={signal} />
        </span>
      )}
      <RowButtons
        name={repo.name}
        menu={{ kind: "project", repoId: repo.id }}
        addLabel={t(remote ? "new_workspace_remote" : "new_workspace")}
        onAdd={usable && mayAdd ? () => void createProjectSession(repo.id) : undefined}
      />
      {jumpNumber && <JumpShortcutBadge number={jumpNumber} />}
    </div>
  );
});

/** How many sessions the project has open, those under another one too. */
function SessionCount({ repositoryId }: { repositoryId: string }) {
  const { t } = useTranslation("sidebar");
  const open = usePacedStore((s) => projectSessions(s, repositoryId).open);
  const running = usePacedStore((s) => projectSessions(s, repositoryId).running);
  if (open === 0) return null;
  const label = [
    t("repo_session_count", { count: open }),
    running > 0 && t("repo_running_count", { count: running }),
  ]
    .filter(Boolean)
    .join(", ");
  return (
    <span className={styles.runningBadge} title={label} aria-label={label} role="img">
      {open}
    </span>
  );
}
