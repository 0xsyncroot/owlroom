import { invoke } from "@tauri-apps/api/core";
import type { TerminalTab } from "../../types/terminal";
import { remoteConnectionForWorkspace } from "./remoteRouting";

/**
 * Terminal tabs of remote workspaces. The local database has no row for
 * such a workspace, so a tab there can't be saved: it lives in this window
 * only, with a negative id that can never meet a database id.
 */
interface RemoteTabs {
  connectionId: string;
  tabs: TerminalTab[];
}
const remoteTabs = new Map<string, RemoteTabs>();
let nextRemoteTabId = -1;

function createRemoteTab(workspaceId: string, connectionId: string): TerminalTab {
  const existing = remoteTabs.get(workspaceId)?.tabs ?? [];
  const usedTitles = new Set(existing.map((tab) => tab.title));
  let n = 1;
  while (usedTitles.has(`Terminal ${n}`)) n += 1;
  const tab: TerminalTab = {
    id: nextRemoteTabId--,
    workspace_id: workspaceId,
    title: `Terminal ${n}`,
    kind: "pty",
    is_script_output: false,
    sort_order: existing.reduce((max, t) => Math.max(max, t.sort_order + 1), 0),
    created_at: new Date().toISOString(),
  };
  remoteTabs.set(workspaceId, { connectionId, tabs: [...existing, tab] });
  return tab;
}

/** Drop the tabs of every workspace on a connection that went away. */
export function forgetRemoteTerminalTabs(connectionId: string): void {
  for (const [workspaceId, entry] of remoteTabs) {
    if (entry.connectionId === connectionId) remoteTabs.delete(workspaceId);
  }
}

export async function createTerminalTab(workspaceId: string): Promise<TerminalTab> {
  const connectionId = remoteConnectionForWorkspace(workspaceId);
  if (connectionId) return createRemoteTab(workspaceId, connectionId);
  return invoke("create_terminal_tab", { workspaceId });
}

/** Null for a remote workspace: its setup output stays on the machine that
 *  ran it, so there is no such tab to show here. */
export async function ensureClaudetteTerminalTab(
  workspaceId: string,
  chatSessionId: string,
): Promise<TerminalTab | null> {
  if (remoteConnectionForWorkspace(workspaceId)) return null;
  return invoke("ensure_claudette_terminal_tab", { workspaceId, chatSessionId });
}

export async function deleteTerminalTab(id: number): Promise<void> {
  if (id < 0) {
    for (const [workspaceId, entry] of remoteTabs) {
      if (!entry.tabs.some((tab) => tab.id === id)) continue;
      remoteTabs.set(workspaceId, {
        ...entry,
        tabs: entry.tabs.filter((tab) => tab.id !== id),
      });
    }
    return;
  }
  return invoke("delete_terminal_tab", { id });
}

export async function listTerminalTabs(workspaceId: string): Promise<TerminalTab[]> {
  if (remoteConnectionForWorkspace(workspaceId)) {
    return remoteTabs.get(workspaceId)?.tabs ?? [];
  }
  return invoke("list_terminal_tabs", { workspaceId });
}

export async function updateTerminalTabOrder(
  workspaceId: string,
  tabIds: number[],
): Promise<void> {
  if (remoteConnectionForWorkspace(workspaceId)) {
    const entry = remoteTabs.get(workspaceId);
    if (!entry) return;
    const rank = new Map(tabIds.map((id, index) => [id, index]));
    const place = (tab: TerminalTab) => rank.get(tab.id) ?? tabIds.length;
    remoteTabs.set(workspaceId, {
      ...entry,
      tabs: [...entry.tabs]
        .sort((a, b) => place(a) - place(b))
        .map((tab, index) => ({ ...tab, sort_order: index })),
    });
    return;
  }
  return invoke("update_terminal_tab_order", { workspaceId, tabIds });
}
