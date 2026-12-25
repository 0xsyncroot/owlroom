import i18n from "../../i18n";
import type { ChatSession } from "../../types/chat";
import type { LiveClaudeSession } from "../../types/claudeSession";
import type { Workspace } from "../../types/workspace";
import { parseChatTimestamp } from "../../utils/parseChatTimestamp";
import { calledName, groupSessions, sessionNameOrNull } from "./sessionGroup";

/** Enough to know a message again; the place cuts it to its width. */
const PROMPT_WORDS = 10;

/** The names by time that were already written, for one language and day. A
 *  thousand sessions are named again when one of them changes. */
let written: { key: string; names: Map<string, string> } = { key: "", names: new Map() };

const dayKey = (now: Date) => `${i18n.language} ${now.toDateString()}`;

function openedAt(createdAt: string | null | undefined, now: Date): string {
  const key = dayKey(now);
  if (written.key !== key) written = { key, names: new Map() };
  const known = written.names.get(createdAt ?? "");
  if (known !== undefined) return known;
  const name = writeOpenedAt(createdAt, now);
  written.names.set(createdAt ?? "", name);
  return name;
}

function writeOpenedAt(createdAt: string | null | undefined, now: Date): string {
  const name = i18n.t("sidebar:new_workspace");
  const at = parseChatTimestamp(createdAt);
  if (!Number.isFinite(at)) return name;
  const opened = new Date(at);
  const today = opened.toDateString() === now.toDateString();
  const time = new Intl.DateTimeFormat(i18n.language, {
    hour: "2-digit",
    minute: "2-digit",
    ...(today ? {} : { day: "numeric", month: "short" }),
  }).format(opened);
  return `${name} ${time}`;
}

type Folder = Pick<Workspace, "id" | "repository_id" | "name" | "branch_name" | "status" | "in_project">;
type Session = Pick<ChatSession, "id" | "name" | "status" | "name_edited" | "parent_session_id" | "is_lead" | "claude_name"> &
  Partial<Pick<ChatSession, "created_at">>;
interface Sessions {
  workspaces: readonly Folder[];
  sessionsByWorkspace: Readonly<Record<string, readonly Session[] | undefined>>;
}

let made: (Sessions & { key: string; names: ReadonlyMap<string, string> }) | null = null;

/** "New session 14:05" for every open session without a name, by id. Those of
 *  one project that were opened in the same minute get a number: "(2)". */
function openedNames({ workspaces, sessionsByWorkspace }: Sessions): ReadonlyMap<string, string> {
  const now = new Date();
  const key = dayKey(now);
  if (
    made?.key === key &&
    made.workspaces === workspaces &&
    made.sessionsByWorkspace === sessionsByWorkspace
  ) {
    return made.names;
  }
  const unnamed: { id: string; project: string; createdAt: string }[] = [];
  for (const ws of workspaces) {
    const open = sessionsByWorkspace[ws.id]?.filter((s) => s.status === "Active");
    if (!open?.length) continue;
    const mainId = groupSessions(open).main?.id;
    for (const session of open) {
      if (sessionNameOrNull(session, ws, mainId) !== null) continue;
      unnamed.push({
        id: session.id,
        project: ws.repository_id,
        createdAt: session.created_at ?? "",
      });
    }
  }
  // By id, too, so that a number stays with its session.
  unnamed.sort((a, b) =>
    a.createdAt === b.createdAt ? (a.id < b.id ? -1 : 1) : a.createdAt < b.createdAt ? -1 : 1,
  );
  const names = new Map<string, string>();
  const alike = new Map<string, number>();
  for (const { id, project, createdAt } of unnamed) {
    const name = openedAt(createdAt, now);
    const nth = (alike.get(`${project}\n${name}`) ?? 0) + 1;
    alike.set(`${project}\n${name}`, nth);
    names.set(id, nth > 1 ? `${name} (${nth})` : name);
  }
  made = { workspaces, sessionsByWorkspace, key, names };
  return names;
}

type Live = Readonly<
  Record<string, Pick<LiveClaudeSession, "claude_name" | "is_lead" | "parent_session_id">>
>;

/** The name other sessions use, for one whose Claude is known here before the
 *  session itself is. */
export function liveName(s: { claudeSessions?: Live }, sessionId: string | null | undefined) {
  return sessionId ? calledName(s.claudeSessions?.[sessionId]) : null;
}

/**
 * What stands for the name of a session that has none, so that several of
 * them can be told apart: the start of its first message, which stays the same
 * for its life, else when it was opened. `createdAt` is for one that isn't
 * open or not known yet.
 */
export function unnamedName(
  s: Sessions & { claudeSessions?: Live; claudeFirstPrompts?: Readonly<Record<string, string>> },
  sessionId: string | null | undefined,
  createdAt?: string | null,
): string {
  const called = liveName(s, sessionId);
  if (called) return called;
  const prompt = sessionId ? s.claudeFirstPrompts?.[sessionId] : undefined;
  const words = prompt?.trim().split(/\s+/).filter(Boolean) ?? [];
  if (words.length > 0) {
    return words.slice(0, PROMPT_WORDS).join(" ") + (words.length > PROMPT_WORDS ? "…" : "");
  }
  return (sessionId && openedNames(s).get(sessionId)) || openedAt(createdAt, new Date());
}
