// The dashboard's session rows: one per session that is open, waiting,
// finished or failed, for every agent and machine. No React, no store
// access; `useSessionRows` feeds it.

import type { ClaudeSessionEnd, ClaudeSessionEntry, SessionAgent, SessionViewer } from "../../types/claudeSession";
import type { ChatSession } from "../../types/chat";
import type { Workspace } from "../../types/workspace";
import { subagentSessionKey } from "../../types/subagent";
import i18n from "../../i18n";
import { isAgentBusy } from "../../utils/agentStatus";
import { claudeNeedsYou } from "../claude-session/claudeStatus";
import { otherViewers } from "../claude-session/people";
import { foldText } from "../claude-session/sentPrompts";
import { agentName } from "../claude-session/sessionAgent";
import { groupSessions, sessionNameOrNull } from "../sessions/sessionGroup";
import { liveName, unnamedName } from "../sessions/unnamed";
import type { SessionSign } from "../sessions/sessionRowState";
import { planSummary, type DashboardGroupBy, type DashboardStatusFilter } from "./dashboardModel";

/** Row states in list order: whoever waits for you first. */
export const SESSION_STATES = ["needs-you", "running", "done", "failed", "idle"] as const;
export type SessionState = (typeof SESSION_STATES)[number];

/** What a session wants from the person, in the terms Claude's own sessions
 *  use, so that one function words it for every agent. */
export interface SessionNeed {
  reason: "confirm" | "question" | "plan";
  /** "Bash: npm test" for `confirm`, the question, or the plan's title. */
  detail: string | null;
}

export interface SessionRow {
  /** The chat session, or the workspace while its sessions are unknown. */
  id: string;
  sessionId: string | null;
  workspaceId: string;
  name: string;
  /** False while nobody named it: `name` is then its first message or the
   *  time it was opened. */
  named: boolean;
  createdAt: string;
  /** The first session of its folder, which carries the folder's cost. */
  main: boolean;
  workspaceName: string;
  /** Only when it says more than the workspace's name. */
  branch: string | null;
  repoId: string;
  repoName: string;
  state: SessionState;
  /** Idle because the agent was stopped: no error, but worth a word. */
  stopped: boolean;
  /** Nobody works there, but commands of it still run. */
  inBackground: boolean;
  need: SessionNeed | null;
  /** This person is tagged there and hasn't been there since. */
  taggedMe: boolean;
  /** When the state began, or null when nobody recorded it. */
  sinceMs: number | null;
  /** A live process or a turn in progress. */
  open: boolean;
  /** Claude in its own terminal. */
  claude: boolean;
  shared: boolean;
  /** Names of the other people in the session, comma-joined, so that an
   *  unchanged row compares equal. */
  people: string;
  /** Who sent the last message, when it was someone else. */
  lastSender: string | null;
  /** The start of the newest prompt in a Claude session, or "". */
  prompt: string;
  /** Who wrote it; "" when nobody knows. */
  promptBy: string;
  promptIsMine: boolean;
  /** What went wrong, when the agent said so. */
  problem: string | null;
  /** The paired machine that runs it; null for this one. */
  connectionId: string | null;
  machine: string | null;
}

type RowWorkspace = Pick<
  Workspace,
  "id" | "name" | "branch_name" | "in_project" | "status" | "repository_id" | "agent_status" | "remote_connection_id"
>;
type RowSession = Pick<
  ChatSession,
  "id" | "name" | "status" | "agent_status" | "needs_attention" | "attention_kind" | "name_edited" | "parent_session_id" | "is_lead" | "claude_name"
> &
  Partial<Pick<ChatSession, "created_at">>;

type Person = Pick<SessionViewer, "name" | "role">;

export interface SessionRowsInput {
  /** Active workspaces. */
  workspaces: readonly RowWorkspace[];
  repoName: (repoId: string) => string;
  machineName: (connectionId: string) => string;
  sessionsByWorkspace: Readonly<Record<string, readonly RowSession[] | undefined>>;
  selectedSessionIds: Readonly<Record<string, string | undefined>>;
  claudeSessions: Readonly<Record<string, ClaudeSessionEntry>>;
  /** The start of a session's first message, by session. */
  claudeFirstPrompts?: Readonly<Record<string, string>>;
  claudeSessionEnds: Readonly<Record<string, ClaudeSessionEnd>>;
  /** Who has a session, where it isn't Claude. */
  sessionHolders?: Readonly<Record<string, SessionAgent>>;
  /** Sessions this person is tagged in, with their workspace. */
  claudeTagged: Readonly<Record<string, string>>;
  /** The finished turn this person has looked at, by session. */
  claudeSeenDone: Readonly<Record<string, number>>;
  /** This person, as others see them. */
  me: Person | null;
  /** This window's id among a session's viewers. */
  ownViewerId: (entry: ClaudeSessionEntry) => string | null;
  agentQuestions: Readonly<Record<string, { questions: readonly { question: string }[] } | undefined>>;
  agentApprovals: Readonly<
    Record<string, { kind?: string; details?: readonly { labelKey: string; value: string }[] } | undefined>
  >;
  planApprovals: Readonly<Record<string, { planContent?: string | null } | undefined>>;
  subagentControls: Readonly<Record<string, readonly unknown[] | undefined>>;
  hasLiveAgents: (sessionId: string) => boolean;
  /** Workspaces with a finished turn nobody looked at yet. */
  unreadCompletions: ReadonlySet<string>;
  /** Start of the running turn, by workspace. */
  promptStartTime: Readonly<Record<string, number | undefined>>;
  /** End of the finished turn, by workspace. */
  finishedAt: Readonly<Record<string, number | undefined>>;
}

function firstLine(text: string | null | undefined): string {
  return text?.split(/\r?\n/).find((line) => line.trim())?.trim() ?? "";
}

function claudeNeed({ waiting }: ClaudeSessionEntry): SessionNeed | null {
  if (!waiting || !claudeNeedsYou(waiting)) return null;
  return { reason: waiting.reason as SessionNeed["reason"], detail: firstLine(waiting.detail) || null };
}

function storeNeed(input: SessionRowsInput, session: RowSession, connectionId: string | null): SessionNeed | null {
  const question = input.agentQuestions[session.id];
  if (question) {
    return { reason: "question", detail: firstLine(question.questions[0]?.question) || null };
  }

  const approval = input.agentApprovals[session.id];
  if (approval) {
    const value = (key: string) =>
      firstLine(approval.details?.find((d) => d.labelKey === key)?.value);
    const command = value("command");
    if (command) return { reason: "confirm", detail: `Bash: ${command}` };
    const path = value("path");
    const edit = path && approval.kind === "fileChange";
    return { reason: "confirm", detail: edit ? `Edit: ${path}` : null };
  }
  // A resolved control leaves an empty list behind, so test the length.
  if ((input.subagentControls[subagentSessionKey(connectionId, session.id)]?.length ?? 0) > 0) {
    return { reason: "confirm", detail: null };
  }

  const plan = input.planApprovals[session.id];
  if (plan) return { reason: "plan", detail: planSummary(plan.planContent) || null };

  if (session.needs_attention) {
    return { reason: session.attention_kind === "Plan" ? "plan" : "question", detail: null };
  }
  return null;
}

/** A prompt keeps the name its writer had. This person's own is one of the
 *  names they have now: here, or in that session. */
function isMine(input: SessionRowsInput, entry: ClaudeSessionEntry, writer: Person): boolean {
  const ownId = input.ownViewerId(entry);
  return [input.me, entry.viewers.find((v) => v.id === ownId)].some(
    (me) => me && me.name !== "" && me.name === writer.name && me.role === writer.role,
  );
}

function claudeState(
  entry: ClaudeSessionEntry,
  { needed, seen }: { needed: boolean; seen: number | undefined },
): SessionState {
  if (needed) return "needs-you";
  if (entry.state === "running") return "running";
  if (entry.in_background?.helpers) return "running";
  if (entry.waiting?.reason === "failed") return "failed";
  // Claude says "done" until it works again; it is news until it was read.
  if (entry.waiting?.reason === "done") return entry.waiting.since_ms === seen ? "idle" : "done";
  return "idle";
}

/** One row per session, in list order. */
export function buildSessionRows(input: SessionRowsInput): SessionRow[] {
  const rows: SessionRow[] = [];
  const claudeByWorkspace = new Map<string, ClaudeSessionEntry[]>();
  for (const entry of Object.values(input.claudeSessions)) {
    const list = claudeByWorkspace.get(entry.workspace_id);
    if (list) list.push(entry);
    else claudeByWorkspace.set(entry.workspace_id, [entry]);
  }

  for (const ws of input.workspaces) {
    const connectionId = ws.remote_connection_id ?? null;
    const base = {
      workspaceId: ws.id,
      workspaceName: ws.name,
      branch: ws.branch_name || null,
      repoId: ws.repository_id,
      repoName: input.repoName(ws.repository_id),
      stopped: false,
      inBackground: false,
      need: null,
      taggedMe: false,
      sinceMs: null,
      open: false,
      claude: false,
      shared: false,
      people: "",
      lastSender: null,
      prompt: "",
      promptBy: "",
      promptIsMine: false,
      problem: null,
      connectionId,
      machine: connectionId === null ? null : input.machineName(connectionId),
    } satisfies Partial<SessionRow>;
    const sessions = (input.sessionsByWorkspace[ws.id] ?? []).filter((s) => s.status === "Active");
    const mainId = groupSessions(sessions).main?.id;
    // A Claude can be known before its session is.
    const nameOf = (session: RowSession | undefined, id = session?.id) => {
      const main = !id || !mainId || id === mainId;
      const name =
        (session ? null : liveName(input, id)) ??
        sessionNameOrNull(session, main ? ws : null, mainId);
      const createdAt = session?.created_at ?? "";
      return { name: name ?? unnamedName(input, id, createdAt), named: name !== null, createdAt, main };
    };
    const first = rows.length;

    for (const entry of claudeByWorkspace.get(ws.id) ?? []) {
      if (entry.state === "exited") continue;
      const need = claudeNeed(entry);
      const taggedMe = entry.chat_session_id in input.claudeTagged;
      const others = otherViewers(entry, input.ownViewerId(entry));
      const sender = entry.last_send?.viewer;
      const called = nameOf(
        sessions.find((s) => s.id === entry.chat_session_id),
        entry.chat_session_id,
      );
      // While the first message is the only one, the row is called by it already.
      const isName =
        !called.named &&
        entry.last_prompt?.preview === input.claudeFirstPrompts?.[entry.chat_session_id];
      const prompt = isName ? null : entry.last_prompt;
      rows.push({
        ...base,
        id: entry.chat_session_id,
        sessionId: entry.chat_session_id,
        ...called,
        state: claudeState(entry, {
          needed: !!need || taggedMe,
          seen: input.claudeSeenDone[entry.chat_session_id],
        }),
        inBackground: !!entry.in_background?.commands,
        need,
        taggedMe,
        sinceMs:
          need || (entry.state !== "running" && entry.waiting)
            ? (entry.waiting?.since_ms ?? null)
            : entry.state_since_ms,
        open: true,
        claude: true,
        shared: entry.shared,
        people: others.map((v) => v.name).join(", "),
        lastSender: sender && others.some((v) => v.id === sender.id) ? sender.name : null,
        prompt: prompt?.preview ?? "",
        promptBy: prompt?.name ?? "",
        promptIsMine: !!prompt && isMine(input, entry, prompt),
        problem: entry.waiting?.reason === "failed" ? firstLine(entry.waiting.detail) || null : null,
      });
    }

    for (const session of sessions) {
      if (input.claudeSessions[session.id]) continue;
      const need = storeNeed(input, session, connectionId);
      const running = isAgentBusy(session.agent_status) || input.hasLiveAgents(session.id);
      const end = input.claudeSessionEnds[session.id];
      const row = { ...base, id: session.id, sessionId: session.id, ...nameOf(session) };
      if (need) {
        rows.push({ ...row, state: "needs-you", need, open: true });
      } else if (running) {
        rows.push({
          ...row,
          state: "running",
          open: true,
          sinceMs: input.promptStartTime[ws.id] ?? null,
        });
      } else if (end?.kind === "error") {
        rows.push({ ...row, state: "failed", claude: true, problem: firstLine(end.message) || null });
      } else if (end?.kind === "exited" && end.code) {
        const problem = i18n.t("chat:claude_ended_code", {
          code: end.code,
          agent: agentName(input.sessionHolders?.[session.id] ?? "claude"),
        });
        rows.push({ ...row, state: "failed", claude: true, problem });
      } else if (session.agent_status === "Stopped") {
        rows.push({ ...row, state: "idle", stopped: true });
      } else if (session.agent_status === "IdleWithBackground") {
        rows.push({ ...row, state: "idle", open: true });
      }
    }

    // Some facts are only known for the workspace: a finished turn, or an
    // agent whose sessions this window hasn't loaded. They belong to the
    // session on screen there.
    const mine = rows.slice(first);
    const has = (state: SessionState) => mine.some((r) => r.state === state);
    let state: SessionState | null = null;
    if (isAgentBusy(ws.agent_status)) {
      if (!has("running") && !has("needs-you")) state = "running";
    } else if (mine.length === 0) {
      if (input.unreadCompletions.has(ws.id)) state = "done";
      else if (ws.agent_status === "Stopped") state = "idle";
      else if (typeof ws.agent_status === "object") state = "failed";
    }
    if (state) {
      const taken = new Set(mine.map((r) => r.id));
      const session =
        sessions.find((s) => s.id === input.selectedSessionIds[ws.id] && !taken.has(s.id)) ??
        sessions.find((s) => !taken.has(s.id));
      const since =
        state === "running"
          ? input.promptStartTime[ws.id]
          : state === "done"
            ? input.finishedAt[ws.id]
            : null;
      rows.push({
        ...base,
        id: session?.id ?? ws.id,
        sessionId: session?.id ?? null,
        ...nameOf(session),
        state,
        stopped: ws.agent_status === "Stopped",
        open: state === "running",
        sinceMs: since ?? null,
        problem:
          ws.agent_status && typeof ws.agent_status === "object"
            ? firstLine(ws.agent_status.Error) || null
            : null,
      });
    }
  }
  return rows.sort(byStateThenTime);
}

/** `localeCompare` looks its rules up again on every call. */
const { compare } = new Intl.Collator();

/** Within a state the latest first. */
function byStateThenTime(a: SessionRow, b: SessionRow): number {
  const order = SESSION_STATES.indexOf(a.state) - SESSION_STATES.indexOf(b.state);
  if (order !== 0) return order;
  if (a.sinceMs !== b.sinceMs) {
    if (a.sinceMs === null) return 1;
    if (b.sinceMs === null) return -1;
    return b.sinceMs - a.sinceMs;
  }
  return compare(a.name, b.name) || compare(a.id, b.id);
}

function sameRow(a: SessionRow, b: SessionRow): boolean {
  return (Object.keys(b) as (keyof SessionRow)[]).every((key) =>
    key === "need"
      ? a.need?.reason === b.need?.reason && a.need?.detail === b.need?.detail
      : a[key] === b[key],
  );
}

/** Keep the previous object of every row that didn't change, so that a
 *  memoized row re-renders only for its own session. */
export function reuseRows(previous: readonly SessionRow[], next: readonly SessionRow[]): SessionRow[] {
  const known = new Map(previous.map((row) => [row.id, row]));
  return next.map((row) => {
    const old = known.get(row.id);
    return old && sameRow(old, row) ? old : row;
  });
}

// --- Counts, filters and groups ----------------------------------------

export type SessionCounts = Record<Exclude<DashboardStatusFilter, "all">, number>;

export function countSessions(rows: readonly SessionRow[]): SessionCounts {
  const counts: SessionCounts = { open: 0, "needs-you": 0, running: 0, done: 0, failed: 0 };
  for (const row of rows) {
    if (row.open) counts.open++;
    if (row.state !== "idle") counts[row.state]++;
  }
  return counts;
}

export function filterRows(
  rows: readonly SessionRow[],
  query: string,
  filter: DashboardStatusFilter,
): SessionRow[] {
  const q = foldText(query.trim());
  return rows.filter((row) => {
    if (filter === "open" ? !row.open : filter !== "all" && row.state !== filter) return false;
    if (!q) return true;
    return [
      row.name,
      row.workspaceName,
      row.branch,
      row.repoName,
      row.machine,
      row.promptBy,
      row.prompt,
    ].some((text) => !!text && foldText(text).includes(q));
  });
}

export interface SessionGroup {
  /** Repo id, state, connection id ("" for this machine) or "all". */
  key: string;
  title: string;
  rows: SessionRow[];
  /** Rows per state, in list order; zeros and idle left out. */
  summary: { state: SessionState; count: number }[];
}

function groupKey(row: SessionRow, groupBy: DashboardGroupBy): string {
  switch (groupBy) {
    case "project":
      return row.repoId;
    case "status":
      return row.state;
    case "machine":
      return row.connectionId ?? "";
    case "none":
      return "all";
  }
}

/** Rows keep their order inside a group. Projects follow the sidebar. */
export function groupRows(
  rows: readonly SessionRow[],
  groupBy: DashboardGroupBy,
  repoOrder: readonly string[],
): SessionGroup[] {
  const buckets = new Map<string, SessionRow[]>();
  for (const row of rows) {
    const key = groupKey(row, groupBy);
    const list = buckets.get(key);
    if (list) list.push(row);
    else buckets.set(key, [row]);
  }
  const rank = (key: string) => {
    if (groupBy === "machine") return key === "" ? 0 : 1;
    const order: readonly string[] = groupBy === "project" ? repoOrder : SESSION_STATES;
    const i = order.indexOf(key);
    return i === -1 ? Number.MAX_SAFE_INTEGER : i;
  };
  return [...buckets]
    .map(([key, list]) => ({
      key,
      title:
        groupBy === "project" ? list[0].repoName : groupBy === "machine" ? (list[0].machine ?? "") : key,
      rows: list,
      summary: SESSION_STATES.filter((state) => state !== "idle")
        .map((state) => ({ state, count: list.filter((r) => r.state === state).length }))
        .filter((s) => s.count > 0),
    }))
    .sort((a, b) => rank(a.key) - rank(b.key) || a.title.localeCompare(b.title));
}

/** Whoever waits for the person comes first, whatever the project or the
 *  machine: a decision must not be somewhere down the list. */
export const WAITING_GROUP = "needs-you";

export function groupWithWaiting(
  rows: readonly SessionRow[],
  groupBy: DashboardGroupBy,
  repoOrder: readonly string[],
): SessionGroup[] {
  if (groupBy !== "project" && groupBy !== "machine") return groupRows(rows, groupBy, repoOrder);
  const waiting = rows.filter((row) => row.state === "needs-you");
  if (waiting.length === 0) return groupRows(rows, groupBy, repoOrder);
  const others = rows.filter((row) => row.state !== "needs-you");
  return [
    { key: WAITING_GROUP, title: "", rows: waiting, summary: [] },
    ...groupRows(others, groupBy, repoOrder),
  ];
}

/** Which row stands where, for as long as nothing may move. */
export type RowPlaces = readonly { key: string; title: string; ids: readonly string[] }[];

export const placesOf = (groups: readonly SessionGroup[]): RowPlaces =>
  groups.map(({ key, title, rows }) => ({ key, title, ids: rows.map((row) => row.id) }));

/**
 * The groups with every row where it was, so that nothing moves under the
 * pointer. A row that belongs elsewhere now, or no longer matches, stays
 * until then; one that is gone goes; a new one comes last in its group.
 */
export function keepPlaces(
  places: RowPlaces,
  groups: readonly SessionGroup[],
  all: readonly SessionRow[],
): SessionGroup[] {
  const byId = new Map(all.map((row) => [row.id, row]));
  const placed = new Set(places.flatMap((place) => place.ids));
  const live = new Map(groups.map((group) => [group.key, group]));
  const kept: SessionGroup[] = [];
  for (const { key, title, ids } of places) {
    const group = live.get(key);
    live.delete(key);
    const rows = [
      ...ids.flatMap((id) => byId.get(id) ?? []),
      ...(group?.rows.filter((row) => !placed.has(row.id)) ?? []),
    ];
    if (rows.length === 0) continue;
    kept.push({ key, title, rows, summary: group?.summary ?? [] });
  }
  for (const group of live.values()) {
    const rows = group.rows.filter((row) => !placed.has(row.id));
    if (rows.length > 0) kept.push({ ...group, rows });
  }
  return kept;
}

/** The dot of a state; nothing for one that is no news. */
export function stateSign(state: SessionState): SessionSign | null {
  return state === "idle" ? null : state;
}

/** The dot of a row. */
export function rowSign(
  row: Pick<SessionRow, "state" | "need" | "taggedMe" | "inBackground">,
): SessionSign | null {
  if (row.state === "failed" || row.need) return stateSign(row.state);
  if (row.taggedMe) return "tagged";
  return stateSign(row.state) ?? (row.inBackground ? "background" : null);
}
