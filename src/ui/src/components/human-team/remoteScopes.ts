import { ask } from "@tauri-apps/plugin-dialog";
import i18n from "../../i18n";
import { setProjectShared, setWorkspaceShared } from "../../services/tauri/claudeTeam";
import type { RemoteScopes } from "../../stores/slices/claudeTeamSlice";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import { groupSessions } from "../sessions/sessionGroup";
import { sessionNameIn } from "../sessions/sessionName";

/** Every session of a workspace, or of a project in all its workspaces. */
export interface RemoteScope {
  kind: keyof RemoteScopes;
  id: string;
}

const NAMES_SHOWN = 8;

export function isScopeOn(s: Pick<AppState, "remoteScopes">, { kind, id }: RemoteScope): boolean {
  return s.remoteScopes?.[kind].includes(id) === true;
}

/** Whether a switch for the whole workspace says more than the session's own. */
export function hasSeveralSessions(
  s: Pick<AppState, "sessionsByWorkspace">,
  workspaceId: string,
): boolean {
  const { main, nested } = groupSessions(s.sessionsByWorkspace[workspaceId]);
  return main?.is_lead === true || nested.length > 0;
}

type Names = Pick<AppState, "workspaces" | "sessionsByWorkspace" | "claudeSessions">;

/** The sessions that people on other machines don't see yet and then will. */
export function sessionsToOpen(s: Names, { kind, id }: RemoteScope): string[] {
  const workspaces = s.workspaces.filter(
    (w) =>
      w.status === "Active" &&
      !w.remote_connection_id &&
      (kind === "workspaces" ? w.id === id : w.repository_id === id),
  );
  return workspaces.flatMap((w) => {
    const sessions = s.sessionsByWorkspace[w.id];
    // Its sessions were never loaded: the workspace has at least one.
    if (!sessions) return [sessionNameIn(s, w.id, null)];
    return sessions
      .filter((c) => c.status === "Active" && !s.claudeSessions[c.id]?.shared)
      .map((c) => sessionNameIn(s, w.id, c.id));
  });
}

export function namesLine(names: readonly string[]): string {
  const shown = names.slice(0, NAMES_SHOWN).join(", ");
  return names.length > NAMES_SHOWN ? `${shown} +${names.length - NAMES_SHOWN}` : shown;
}

async function agrees(scope: RemoteScope): Promise<boolean> {
  const names = sessionsToOpen(useAppStore.getState(), scope);
  const text = [
    names.length > 0 && i18n.t("panel:remote_scope_names", { names: namesLine(names) }),
    i18n.t("chat:claude_private"),
    i18n.t("panel:remote_scope_claude_sees"),
  ]
    .filter(Boolean)
    .join("\n\n");
  return ask(text, {
    title: i18n.t(
      scope.kind === "workspaces" ? "panel:remote_scope_workspace" : "panel:remote_scope_project",
    ),
    kind: "warning",
    okLabel: i18n.t("panel:remote_scope_on"),
    cancelLabel: i18n.t("common:cancel"),
  }).catch(() => false);
}

/** Turning it on opens sessions that aren't on screen, so it says which ones
 *  first. Turning it off works at once. */
export async function setScopeRemote(scope: RemoteScope, on: boolean): Promise<void> {
  if (on && !(await agrees(scope))) return;
  await setScopeRemoteNow(scope, on);
}

/** The same where the screen has said it already. Whether it worked. */
export async function setScopeRemoteNow({ kind, id }: RemoteScope, on: boolean): Promise<boolean> {
  const store = useAppStore.getState();
  try {
    await (kind === "workspaces" ? setWorkspaceShared(id, on) : setProjectShared(id, on));
    store.setRemoteScope(kind, id, on);
    return true;
  } catch (error) {
    console.error("[remote] failed for", kind, error);
    store.addToast(i18n.t("chat:claude_share_failed"));
    return false;
  }
}
