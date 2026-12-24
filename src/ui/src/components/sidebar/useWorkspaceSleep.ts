import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { sleepWorkspace, wakeWorkspace } from "../../services/tauri";
import { useAppStore } from "../../stores/useAppStore";

const inFlight = new Set<string>();

/**
 * Sleep is optimistic, like archive: the row flips to sleeping right away
 * (which also makes `TerminalPanel` close the workspace's PTYs) and rolls
 * back if the backend refuses, which throws. Sleeping the open workspace
 * deselects it, since opening a workspace is what wakes it. False when there
 * was nothing to do.
 */
export async function putToSleep(wsId: string): Promise<boolean> {
  if (inFlight.has(wsId)) return false;
  const store = useAppStore.getState();
  const snapshot = store.workspaces.find((w) => w.id === wsId);
  if (!snapshot || snapshot.sleeping) return false;
  inFlight.add(wsId);
  const wasSelected = store.selectedWorkspaceId === wsId;
  store.updateWorkspace(wsId, { sleeping: true, agent_status: "Idle" });
  if (wasSelected) store.selectWorkspace(null);
  try {
    await sleepWorkspace(wsId);
    return true;
  } catch (e) {
    console.error("Failed to sleep workspace:", e);
    useAppStore.getState().updateWorkspace(wsId, {
      sleeping: false,
      agent_status: snapshot.agent_status,
    });
    throw e;
  } finally {
    inFlight.delete(wsId);
  }
}

/** Sleep / wake handlers for the sidebar's workspace context menu. */
export function useWorkspaceSleep() {
  const { t } = useTranslation("sidebar");

  const sleep = useCallback(
    async (wsId: string) => {
      try {
        await putToSleep(wsId);
      } catch (e) {
        useAppStore.getState().addToast(t("sleep_workspace_failed", { error: String(e) }));
      }
    },
    [t],
  );

  const wake = useCallback(
    async (wsId: string) => {
      const store = useAppStore.getState();
      store.updateWorkspace(wsId, { sleeping: false });
      try {
        await wakeWorkspace(wsId);
      } catch (e) {
        console.error("Failed to wake workspace:", e);
        const after = useAppStore.getState();
        after.updateWorkspace(wsId, { sleeping: true });
        after.addToast(t("wake_workspace_failed", { error: String(e) }));
      }
    },
    [t],
  );

  return useMemo(() => ({ sleep, wake }), [sleep, wake]);
}
