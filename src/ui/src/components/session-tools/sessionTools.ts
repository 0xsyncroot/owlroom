import { useAppStore } from "../../stores/useAppStore";
import type { ServerScope, ServerSeen } from "../../types/sessionOffers";
import type { SlashCommand } from "../../services/tauri/slashCommands";

export const SERVERS_MODAL = "sessionServers";
export const SKILLS_MODAL = "sessionSkills";

export type SessionTool = "mcp" | "skills";

export interface ToolSession extends Record<string, unknown> {
  sessionId: string;
  workspaceId: string;
}

/** What a session of this machine can reach, in a dialog of the app. */
export function openSessionTool(tool: SessionTool, session: ToolSession): void {
  useAppStore.getState().openModal(tool === "mcp" ? SERVERS_MODAL : SKILLS_MODAL, session);
}

export type ServerGroup = "project" | "everywhere" | "account" | "plugin" | "session";

const GROUP_OF: Record<ServerScope, ServerGroup> = {
  project: "project",
  project_own: "project",
  everywhere: "everywhere",
  account: "account",
  plugin: "plugin",
  session: "session",
};

/** The project comes first: it is what differs from one session to the next. */
const SERVER_GROUPS: readonly ServerGroup[] = ["project", "everywhere", "account", "plugin", "session"];

const byName = <T extends { name: string }>(a: T, b: T) => a.name.localeCompare(b.name);

export function serverGroups(servers: readonly ServerSeen[]): { group: ServerGroup; servers: ServerSeen[] }[] {
  return SERVER_GROUPS.map((group) => ({
    group,
    servers: servers.filter((one) => GROUP_OF[one.scope] === group).sort(byName),
  })).filter((one) => one.servers.length > 0);
}

export type SkillGroup = "project" | "user" | "plugin" | "builtin" | "codex";

const SKILL_GROUPS: readonly SkillGroup[] = ["project", "user", "plugin", "codex", "builtin"];

/** The skills among what can be called by name, with those that match `query`.
 *  The files in `commands` folders count: Claude Code treats them the same.
 *  Its own commands, like `/clear`, do not. */
export function skillGroups(
  commands: readonly SlashCommand[],
  query: string,
): { group: SkillGroup; skills: SlashCommand[] }[] {
  const words = query.trim().toLowerCase().replace(/^[/$]/, "");
  const isSkill = (one: SlashCommand) => one.source !== "builtin" || one.group === "skill";
  const matches = (one: SlashCommand) =>
    one.name.toLowerCase().includes(words) || one.description.toLowerCase().includes(words);
  const found = commands.filter((one) => isSkill(one) && matches(one));
  return SKILL_GROUPS.map((group) => ({
    group,
    skills: found.filter((one) => one.source === group).sort(byName),
  })).filter((one) => one.skills.length > 0);
}
