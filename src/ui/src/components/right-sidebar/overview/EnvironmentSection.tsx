import { memo, useId, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { openWorkspaceInApp } from "../../../services/tauri";
import { selectClaudeSession } from "../../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../../stores/useAppStore";
import type { Workspace } from "../../../types";
import type { ClaudeSessionEntry } from "../../../types/claudeSession";
import { NotesRows } from "../../claude-notes/NotesRows";
import { useSessionAgent } from "../../claude-session/sessionAgent";
import { useMachine } from "../../machines/machine";
import { setSessionRemote } from "../../sessions/sessionActions";
import { Icon, Switch, type IconName } from "../../ui";
import { OverviewRow, OverviewSection, PathText } from "./OverviewParts";
import { folderAbove, wslSystem } from "./overviewModel";
import { useClaudeCommand } from "./useClaudeCommand";
import styles from "./Overview.module.css";

/** Where a session works, and the switches that belong to it. */
export const EnvironmentSection = memo(function EnvironmentSection({
  workspace,
  sessionId,
}: {
  workspace: Workspace;
  sessionId: string | null;
}) {
  const { t } = useTranslation("panel");
  const claude = useAppStore(selectClaudeSession(sessionId));
  const holder = useSessionAgent(sessionId);
  const wsl = wslSystem(workspace.worktree_path);
  return (
    <OverviewSection
      title={t("environment")}
      aside={
        workspace.remote_connection_id ? (
          <OtherMachine connectionId={workspace.remote_connection_id} />
        ) : (
          <Place icon={<Icon name={wsl ? "terminal" : "system"} size={14} />}>
            {wsl ?? t("this_machine")}
          </Place>
        )
      }
    >
      <FolderRow workspace={workspace} />
      <BranchRow workspace={workspace} />
      {claude && (
        <>
          <NotesRows session={claude} workspace={workspace} />
          {holder === "claude" && (
            <CommandRow session={claude} icon="connector" label={t("connectors")} command="/mcp" />
          )}
          {claude.connectionId === null && <RemoteRow session={claude} />}
        </>
      )}
    </OverviewSection>
  );
});

/** Which computer it is, beside the title: it needs no row of its own. */
function Place({ icon, children }: { icon: ReactNode; children: string }) {
  return (
    <span className={styles.place} title={children}>
      {icon}
      <span className={styles.main}>{children}</span>
    </span>
  );
}

function OtherMachine({ connectionId }: { connectionId: string }) {
  const { t } = useTranslation("panel");
  const { label, style } = useMachine(connectionId);
  return (
    <Place
      icon={
        <span className={styles.machine} style={style}>
          <Icon name="system" size={14} />
        </span>
      }
    >
      {label || t("other_machine")}
    </Place>
  );
}

function FolderRow({ workspace }: { workspace: Workspace }) {
  const { t } = useTranslation("panel");
  const project = useAppStore(
    (s) => s.repositories.find((r) => r.id === workspace.repository_id)?.name,
  );
  const app = useAppStore((s) => s.detectedApps.find((a) => a.category === "file_manager"));
  const path = workspace.worktree_path;
  if (!project && !path) return null;
  const open =
    app && path && !workspace.remote_connection_id
      ? () =>
          void openWorkspaceInApp(app.id, path).catch((error) => {
            console.error("Failed to open the folder:", error);
            useAppStore.getState().addToast(t("folder_failed"));
          })
      : undefined;
  return (
    <OverviewRow
      icon={<Icon name="folder" size={16} />}
      title={open && path ? t("open_folder", { path }) : (path ?? undefined)}
      onClick={open}
    >
      {project && <span className={styles.project}>{project}</span>}
      {project && path && <span className={styles.dot}>·</span>}
      {path && (
        <span className={styles.where}>
          <PathText path={folderAbove(path, project)} />
        </span>
      )}
    </OverviewRow>
  );
}

function BranchRow({ workspace }: { workspace: Workspace }) {
  const { t } = useTranslation("panel");
  // No git there, or no branch checked out.
  if (!workspace.branch_name) return null;
  return (
    <OverviewRow
      icon={<Icon name="branch" size={16} />}
      title={`${workspace.branch_name}\n${t("show_changes")}`}
      onClick={() =>
        useAppStore.getState().setRightSidebarTabForWorkspace(workspace.id, "changes")
      }
    >
      <span className={styles.main}>{workspace.branch_name}</span>
    </OverviewRow>
  );
}

function CommandRow({
  session,
  icon,
  label,
  command,
}: {
  session: ClaudeSessionEntry;
  icon: IconName;
  label: string;
  command: string;
}) {
  const { t } = useTranslation("panel");
  const { off, run } = useClaudeCommand(session.workspace_id, session.chat_session_id);
  return (
    <OverviewRow
      icon={<Icon name={icon} size={16} />}
      title={t("opens_in_terminal", { command })}
      off={off}
      onClick={() => run(command)}
    >
      <span className={styles.main}>{label}</span>
    </OverviewRow>
  );
}

function RemoteRow({ session }: { session: ClaudeSessionEntry }) {
  const { t } = useTranslation(["panel", "chat"]);
  const id = useId();
  const machineShared = useAppStore((s) => s.localServerRunning);
  const [busy, setBusy] = useState(false);
  const flip = async (shared: boolean) => {
    if (busy) return;
    setBusy(true);
    await setSessionRemote(session.chat_session_id, shared);
    setBusy(false);
  };
  return (
    <OverviewRow
      icon={<Icon name="remote" size={16} />}
      title={machineShared ? undefined : t("chat:remote_machine_off")}
      value={
        <Switch
          id={id}
          checked={machineShared && session.shared}
          disabled={!machineShared}
          onChange={(shared) => void flip(shared)}
        />
      }
    >
      <label htmlFor={id} className={styles.main}>
        {t("chat:claude_share")}
      </label>
    </OverviewRow>
  );
}
