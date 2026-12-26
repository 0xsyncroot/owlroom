import i18n from "../../i18n";
import { createWorkspaceOrchestrated } from "../../hooks/useCreateWorkspace";
import {
  archiveWorkspace,
  generateWorkspaceName,
  getRepoConfig,
  renameWorkspace,
  restoreWorkspace,
  sendRemoteCommand,
  startLocalServer,
} from "../../services/tauri";
import { useAppStore } from "../../stores/useAppStore";
import type { Workspace } from "../../types/workspace";
import { isCodeUntrusted } from "../../utils/codeTrust";
import { applySelectedModel } from "../chat/applySelectedModel";
import type { NewChatModelChoice } from "../chat/newChatMenuModel";
import { mayOpenSessions, sayOnlyHostOpens } from "../sessions/mayOpenSessions";
import { extractRemoteWorkspace } from "./remoteWorkspaceResponse";

const archiving = new Set<string>();
const restoring = new Set<string>();
const creatingRemote = new Set<string>();

interface ArchiveScript {
  script: string;
  source: "repo" | "settings";
}

/** The archive script the person still has to look at, if there is one. */
async function scriptToConfirm(ws: Workspace | undefined): Promise<(ArchiveScript & { repoId: string }) | null> {
  const repo = useAppStore.getState().repositories.find((r) => r.id === ws?.repository_id);
  // It cleans up a copy; the project's own folder stays as it is.
  if (!repo || ws?.in_project) return null;
  let script: string | null = repo.archive_script ?? null;
  let source: ArchiveScript["source"] = "settings";
  try {
    const config = await getRepoConfig(repo.id);
    if (config.archive_script) {
      script = config.archive_script;
      source = "repo";
    }
  } catch {
    // No config or error reading it — fall back to per-repo override.
  }
  // Untrusted code: the backend skips the script, so don't ask about it.
  if (!script || repo.archive_script_auto_run || (ws && isCodeUntrusted(ws))) return null;
  return { script, source, repoId: repo.id };
}

/**
 * Archive a workspace. An archive script that needs a look first goes to
 * ConfirmArchiveScriptModal, which then archives by itself.
 */
export async function archiveWorkspaceRow(wsId: string): Promise<void> {
  if (archiving.has(wsId)) return;
  archiving.add(wsId);
  try {
    const store = useAppStore.getState();
    const ws = store.workspaces.find((w) => w.id === wsId);
    if (ws?.remote_connection_id) return await archiveRemoteWorkspace(ws.remote_connection_id, wsId);
    const asks = await scriptToConfirm(ws);
    if (asks) {
      const { repoId, script, source } = asks;
      store.openModal("confirmArchiveScript", { workspaceId: wsId, repoId, script, source });
      return;
    }

    // Selection or workspace data may have changed since the config loaded.
    const current = useAppStore.getState();
    const snapshot = current.workspaces.find((w) => w.id === wsId);
    const wasSelected = current.selectedWorkspaceId === wsId;
    current.updateWorkspace(wsId, { status: "Archived", worktree_path: null, agent_status: "Stopped" });
    if (wasSelected) current.selectWorkspace(null);

    try {
      if (await archiveWorkspace(wsId)) useAppStore.getState().removeWorkspace(wsId);
    } catch (e) {
      console.error("Failed to archive workspace:", e);
      const after = useAppStore.getState();
      // Say why (e.g. it leads an active factory), not just restore the row.
      after.addToast(i18n.t("sidebar:archive_workspace_failed", { error: String(e) }));
      if (!snapshot) return;
      after.updateWorkspace(wsId, snapshot);
      // Only when the person hasn't gone elsewhere in the meantime.
      if (wasSelected && after.selectedWorkspaceId === null) after.selectWorkspace(wsId);
    }
  } finally {
    archiving.delete(wsId);
  }
}

export async function restoreWorkspaceRow(wsId: string): Promise<void> {
  if (restoring.has(wsId)) return;
  restoring.add(wsId);
  try {
    const path = await restoreWorkspace(wsId);
    useAppStore.getState().updateWorkspace(wsId, { status: "Active", worktree_path: path });
  } catch (e) {
    console.error("Failed to restore workspace:", e);
  } finally {
    restoring.delete(wsId);
  }
}

/** Name the folder of a row that has no session to name. */
export async function renameWorkspaceRow(wsId: string, value: string): Promise<void> {
  const name = value.trim();
  const store = useAppStore.getState();
  if (!name || name === store.workspaces.find((w) => w.id === wsId)?.name) return;
  try {
    await renameWorkspace(wsId, name);
    store.updateWorkspace(wsId, { name });
  } catch (e) {
    console.error("Failed to rename workspace:", e);
    store.addToast(i18n.t("sidebar:rename_workspace_failed", { error: String(e) }));
  }
}

/** Open a new session in the project's folder, on the machine the project is
 *  on. `model` decides the agent; null keeps the default. */
export async function createProjectSession(
  repoId: string,
  model: NewChatModelChoice | null = null,
): Promise<void> {
  const repo = useAppStore.getState().repositories.find((r) => r.id === repoId);
  if (repo?.remote_connection_id) return createRemoteSession(repo.remote_connection_id, repoId);
  try {
    await createWorkspaceOrchestrated(repoId, {
      beforeOpen: model
        ? ({ sessionId }) =>
            // The row exists: without the model it still opens, on the default.
            applySelectedModel(sessionId, model.model, model.provider).catch((error: unknown) =>
              console.error("[sessions] could not apply the model:", error),
            )
        : undefined,
    });
  } catch (e) {
    const error = e instanceof Error ? e.message : String(e);
    useAppStore.getState().addToast(i18n.t("sidebar:create_workspace_failed", { error }));
  }
}

async function createRemoteSession(connectionId: string, repoId: string): Promise<void> {
  if (!mayOpenSessions(useAppStore.getState(), connectionId)) return sayOnlyHostOpens();
  const key = `${connectionId}:${repoId}`;
  if (creatingRemote.has(key)) return;
  creatingRemote.add(key);
  try {
    const generated = await generateWorkspaceName();
    const result = await sendRemoteCommand(connectionId, "create_workspace", {
      repository_id: repoId,
      name: generated.slug,
    });
    // Accept both the `{workspace, default_session_id, ...}` wrapper and the
    // bare row older servers return.
    const payload = extractRemoteWorkspace(result);
    if (!payload) throw new Error(i18n.t("sidebar:remote_invalid_workspace"));
    const store = useAppStore.getState();
    store.addWorkspace({ ...payload, remote_connection_id: connectionId });
    store.selectWorkspace(payload.id);
  } catch (e) {
    useAppStore.getState().addToast(i18n.t("sidebar:remote_action_failed", { error: String(e) }));
  } finally {
    creatingRemote.delete(key);
  }
}

async function archiveRemoteWorkspace(connectionId: string, wsId: string): Promise<void> {
  try {
    await sendRemoteCommand(connectionId, "archive_workspace", { workspace_id: wsId });
    const store = useAppStore.getState();
    store.updateWorkspace(wsId, { status: "Archived", worktree_path: null, agent_status: "Stopped" });
    if (store.selectedWorkspaceId === wsId) store.selectWorkspace(null);
  } catch (e) {
    useAppStore.getState().addToast(i18n.t("sidebar:remote_action_failed", { error: String(e) }));
  }
}

/** "Share this machine": without it no session can be opened to others. */
export async function shareThisMachine(): Promise<boolean> {
  const store = useAppStore.getState();
  if (store.localServerRunning) return true;
  try {
    const info = await startLocalServer();
    store.setLocalServerRunning(true);
    store.setLocalServerConnectionString(info.connection_string);
    return true;
  } catch (e) {
    console.error("Failed to start server:", e);
    store.addToast(i18n.t("sidebar:start_server_failed", { error: String(e) }));
    return false;
  }
}
