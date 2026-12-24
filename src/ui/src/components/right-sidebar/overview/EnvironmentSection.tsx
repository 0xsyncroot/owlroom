import { memo, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { openWorkspaceInApp } from "../../../services/tauri";
import { selectClaudeSession } from "../../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../../stores/useAppStore";
import type { Workspace } from "../../../types";
import type { ClaudeSessionEntry } from "../../../types/claudeSession";
import { formatChurn } from "../../../utils/format";
import { useMachine } from "../../machines/machine";
import { setSessionRemote } from "../../sessions/sessionActions";
import { Icon, Switch, type IconName } from "../../ui";
import { changesChurn } from "../changesSummaryModel";
import { OverviewRow, OverviewSection, PathText } from "./OverviewParts";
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
  return (
    <OverviewSection title={t("environment")}>
      {workspace.remote_connection_id ? (
        <OtherMachineRow connectionId={workspace.remote_connection_id} />
      ) : (
        <OverviewRow icon={<Icon name="system" size={16} />}>
          <span className={styles.main}>{t("this_machine")}</span>
        </OverviewRow>
      )}
      <FolderRow workspace={workspace} />
      <BranchRow workspace={workspace} />
      {claude && (
        <>
          <CommandRow session={claude} icon="file-text" label={t("memory")} command="/memory" />
          <CommandRow session={claude} icon="connector" label={t("connectors")} command="/mcp" />
          {claude.connectionId === null && <RemoteRow session={claude} />}
        </>
      )}
    </OverviewSection>
  );
});

function OtherMachineRow({ connectionId }: { connectionId: string }) {
  const { t } = useTranslation("panel");
  const { label, style } = useMachine(connectionId);
  const name = label || t("other_machine");
  return (
    <OverviewRow
      icon={
        <span className={styles.machine} style={style}>
          <Icon name="system" size={16} />
        </span>
      }
      title={name}
    >
      <span className={styles.main}>{name}</span>
    </OverviewRow>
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
      {path && <PathText path={path} />}
    </OverviewRow>
  );
}

function BranchRow({ workspace }: { workspace: Workspace }) {
  const { t } = useTranslation("panel");
  const files = useAppStore((s) => s.diffFiles);
  const { added, removed } = changesChurn(files);
  return (
    <OverviewRow
      icon={<Icon name="branch" size={16} />}
      title={`${workspace.branch_name}\n${t("show_changes")}`}
      onClick={() =>
        useAppStore.getState().setRightSidebarTabForWorkspace(workspace.id, "changes")
      }
      value={
        added + removed > 0 && (
          <span className={styles.number}>
            <span className={styles.added}>{formatChurn(added, "added")}</span>{" "}
            <span className={styles.removed}>{formatChurn(removed, "removed")}</span>
          </span>
        )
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
