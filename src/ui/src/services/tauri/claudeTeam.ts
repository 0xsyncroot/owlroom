import { invoke } from "@tauri-apps/api/core";
import type { ActivityPage } from "../../types/claudeActivity";
import type { ClaudeOverview } from "../../types/claudeOverview";
import type { Person, TeamMember } from "../../types/claudeTeam";
import { sendRemoteCommand } from "./remote";
import { viaSession } from "./remoteRouting";

/** Who is connected to this machine, or to a paired one. Rejects when that
 *  machine has a version that can't tell. */
export async function listTeam(connectionId: string | null): Promise<TeamMember[]> {
  const team = connectionId
    ? ((await sendRemoteCommand(connectionId, "list_team", {})) as TeamMember[] | null)
    : await invoke<TeamMember[] | null>("list_team");
  return team ?? [];
}

/** Call somebody on this machine so for everybody, until they change it
 *  themselves. Without a name they have their own again. */
export function renameTeamMember(id: string, person: Person): Promise<Person> {
  return invoke("rename_team_member", { id, person });
}

/** Entries `listClaudeActivity` returns at most. */
export const ACTIVITY_PAGE = 200;

/** What happened in a session: the newest page, or the one before the entry
 *  `before`. `withChildren` adds the sessions that this one opened. */
export function listClaudeActivity(
  chatSessionId: string,
  withChildren: boolean,
  before?: string,
): Promise<ActivityPage> {
  const limit = ACTIVITY_PAGE;
  return viaSession<ActivityPage>(
    chatSessionId,
    "list_claude_session_activity",
    { with_children: withChildren, before, limit },
    () => invoke("list_claude_session_activity", { chatSessionId, withChildren, before, limit }),
  );
}

export function getClaudeOverview(chatSessionId: string): Promise<ClaudeOverview> {
  return viaSession<ClaudeOverview>(chatSessionId, "get_claude_session_overview", {}, () =>
    invoke("get_claude_session_overview", { chatSessionId }),
  );
}

// -- Remote for more than one session. Only the machine itself does this. --

/** Open every session of a workspace to paired machines, those that come
 *  later too. The sessions tell their change with their own events. */
export function setWorkspaceShared(workspaceId: string, shared: boolean): Promise<unknown> {
  return invoke("set_workspace_shared", { workspaceId, shared });
}

export function setProjectShared(repositoryId: string, shared: boolean): Promise<unknown> {
  return invoke("set_project_shared", { repositoryId, shared });
}

export async function listSharedWorkspaces(): Promise<string[]> {
  return (await invoke<string[] | null>("list_shared_workspaces")) ?? [];
}

export async function listSharedProjects(): Promise<string[]> {
  return (await invoke<string[] | null>("list_shared_projects")) ?? [];
}
