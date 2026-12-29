// The sidebar's two levels. People see projects and sessions; the own copy
// of the code a session works in (a workspace, in our code) is no row of its
// own. Its row is its main session, and the sessions that work on the same
// files are nested under that. Pure: no React, no store.

import type { ChatSession } from "../../types/chat";
import type { Workspace } from "../../types/workspace";
import { isGeneratedName } from "./generatedNames";

/** The name every session starts with, until Claude or a person gives it one. */
const UNTITLED = "New chat";

type GroupSession = Pick<ChatSession, "id" | "status" | "parent_session_id" | "is_lead">;

/** A session that was opened to share work out. */
export function isLeadSession(
  s: { sessionsByWorkspace: Record<string, readonly Pick<ChatSession, "id" | "is_lead">[]> },
  workspaceId: string,
  sessionId: string,
): boolean {
  return s.sessionsByWorkspace[workspaceId]?.find((c) => c.id === sessionId)?.is_lead === true;
}

export interface NestedSession<T> {
  session: T;
  /** 1 for a session right under the row. */
  depth: number;
}

export interface SessionGroup<T> {
  /** Null while the sessions aren't known, or when there are none left. */
  main: T | null;
  nested: NestedSession<T>[];
}

/** What the session is called, or null while nobody named it. */
export function sessionTitle(session: Pick<ChatSession, "name" | "name_edited">): string | null {
  const name = session.name.trim();
  return !name || (name === UNTITLED && !session.name_edited) ? null : name;
}

/** The main session is the lead if there is one, else the first at the top
 *  level. Everything else hangs below it, each under the one that opened it. */
export function groupSessions<T extends GroupSession>(sessions: readonly T[] | undefined): SessionGroup<T> {
  const open = (sessions ?? []).filter((s) => s.status === "Active");
  const ids = new Set(open.map((s) => s.id));
  const parentOf = (s: T) =>
    s.parent_session_id && s.parent_session_id !== s.id && ids.has(s.parent_session_id)
      ? s.parent_session_id
      : null;
  const main = open.find((s) => s.is_lead) ?? open.find((s) => !parentOf(s)) ?? open[0] ?? null;
  if (!main) return { main: null, nested: [] };

  const below = new Map<string, T[]>();
  for (const s of open) {
    if (s.id === main.id) continue;
    const parent = parentOf(s) ?? main.id;
    below.set(parent, [...(below.get(parent) ?? []), s]);
  }
  const nested: NestedSession<T>[] = [];
  const seen = new Set([main.id]);
  const add = (parent: string, depth: number) => {
    for (const session of below.get(parent) ?? []) {
      if (seen.has(session.id)) continue;
      seen.add(session.id);
      nested.push({ session, depth });
      add(session.id, depth + 1);
    }
  };
  add(main.id, 1);
  // Two that name each other as parent hang below nothing.
  for (const session of open) {
    if (!seen.has(session.id)) {
      seen.add(session.id);
      nested.push({ session, depth: 1 });
    }
  }
  return { main, nested };
}

/** Claude's own way to name a session that got no name: "app-3f". */
const MADE_BY_CLAUDE = /-[0-9a-f]{2}$/;
export const isMadeByClaude = (name: string) => MADE_BY_CLAUDE.test(name);

/** What the other sessions call it, unless Claude made that up: it says
 *  nothing about the work, while the first message does. */
export function calledName(
  session: Pick<ChatSession, "claude_name" | "is_lead" | "parent_session_id"> | null | undefined,
): string | null {
  const name = session?.claude_name?.trim();
  if (!session || !name) return null;
  const given = session.is_lead === true || !!session.parent_session_id;
  return given || !isMadeByClaude(name) ? name : null;
}

type NamedWorkspace = Pick<Workspace, "name" | "branch_name" | "status" | "in_project">;

/** The name a person gave the folder, or null when it was made up. */
export function folderName({ name, branch_name: branch, in_project }: NamedWorkspace): string | null {
  // A branch of its own is made from the name and doesn't change with it. So a
  // name that isn't in the branch was given later.
  const renamed = !in_project && !!branch && branch !== name && !branch.endsWith(`/${name}`);
  return renamed || !isGeneratedName(name) ? name : null;
}

/**
 * What a session is called everywhere: its own title, from a person or from
 * Claude, else what the other sessions call it ("Lead 2", or the name its lead
 * gave it), else for the main session the name a person gave the folder. Null
 * while it has no name; `sessionName` then says "New session".
 */
export function sessionNameOrNull(
  session:
    | Pick<ChatSession, "id" | "name" | "name_edited" | "claude_name" | "is_lead" | "parent_session_id">
    | null
    | undefined,
  workspace: NamedWorkspace | null | undefined,
  mainId: string | null | undefined,
): string | null {
  const own = session && (sessionTitle(session) ?? calledName(session));
  if (own) return own;
  if (!workspace || (session && session.id !== mainId)) return null;
  // Its sessions are closed: the name is all that tells it from others.
  return workspace.status === "Archived" ? workspace.name : folderName(workspace);
}
