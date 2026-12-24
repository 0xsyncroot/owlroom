import { useAppStore } from "../../../stores/useAppStore";

/** Open the right panel at its Overview. */
export function showOverview(workspaceId: string): void {
  const store = useAppStore.getState();
  store.setRightSidebarTabForWorkspace(workspaceId, "tasks");
  if (!store.rightSidebarVisible) store.toggleRightSidebar();
}
