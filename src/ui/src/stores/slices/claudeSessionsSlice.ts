import type { StateCreator } from "zustand";
import type {
  ClaudeLastPrompt,
  ClaudeSessionChanged,
  ClaudeSessionEnd,
  ClaudeSessionEntry,
  CoworkIdentity,
  LiveClaudeSession,
} from "../../types/claudeSession";
import type { ClaudeSignInStatus, SavedClaudeKey } from "../../services/tauri/claudeSignIn";
import { ownViewerId } from "../../components/claude-session/people";
import type { AppState } from "../useAppStore";
import { withHolders } from "./sessionAgentsSlice";

/** Claude Code sessions running in a terminal, on this machine and on the
 *  paired ones, keyed by chat session id. */
export interface ClaudeSessionsSlice {
  claudeSessions: Record<string, ClaudeSessionEntry>;
  /** Why a session's terminal closed, until it runs again. */
  claudeSessionEnds: Record<string, ClaudeSessionEnd>;
  /** The process that last ended in each session on this machine, so an
   *  event that was still on its way can't bring it back. */
  claudeSessionLastExit: Record<string, number>;
  /** By session, the end of a turn (`since_ms`) that this person has seen. */
  claudeSeenDone: Record<string, number>;
  /** By session, the start of its first message, for the name of one without a
   *  title. A host that tells only the newest message gives the first that
   *  this window saw. Stays when Claude ends. */
  claudeFirstPrompts: Record<string, string>;
  /** By workspace, what was last sent to one of its sessions. Stays when
   *  Claude ends. */
  claudeLastPrompts: Record<string, ClaudeLastPrompt>;
  /** Sessions this window asked to stop. Their exit code is the kill's, not
   *  a failure of Claude's. */
  claudeStopsAsked: Record<string, boolean>;
  /** Sessions showing their saved messages instead of the terminal. */
  claudeHistoryOpen: Record<string, boolean>;
  /** Sessions with the list of sent messages open beside the terminal. */
  claudeSentOpen: Record<string, boolean>;
  coworkIdentity: CoworkIdentity | null;
  /** This window's viewer id on each paired machine. */
  claudeViewerIds: Record<string, string>;
  /** Sessions whose opening notice was dismissed. */
  claudeNoticesSeen: Record<string, boolean>;
  /** How new sessions of this machine sign in. Null until it is read. */
  claudeSignIn: ClaudeSignInStatus | null;
  /** When a person last changed it, in ms. */
  claudeSignInChangedAt: number;
  /** When a key was last saved or removed, in ms. Choosing another way to sign
   *  in leaves the key of the sessions that run. */
  claudeKeyChangedAt: number;
  /** The sign-in of Claude Code that goes on in the browser. It outlives what
   *  started it. */
  claudeLogin: { manualUrl: string | null } | null;
  /** How many of them could not even start. Nothing tells of their end. */
  claudeLoginsRefused: number;
  /** Sessions whose person chose to sign in on Claude's own screen. */
  claudeTerminalSignIns: Record<string, true>;
  /** By session, the address that could not check the key saved there. */
  claudeKeyUnchecked: Record<string, string>;

  /** What was sent before this window opened. */
  setClaudeLastPrompts: (prompts: readonly ClaudeLastPrompt[]) => void;
  applyClaudeSessionChanged: (payload: ClaudeSessionChanged) => void;
  /** Take the full list of one machine; its sessions not in it are gone. */
  replaceClaudeSessions: (connectionId: string | null, sessions: LiveClaudeSession[]) => void;
  endClaudeSession: (sessionId: string, end: ClaudeSessionEnd) => void;
  clearClaudeSessionEnd: (sessionId: string) => void;
  setClaudeStopAsked: (sessionId: string, asked: boolean) => void;
  /** The person has this session in front of them. */
  markClaudeDoneSeen: (sessionId: string) => void;
  setClaudeHistoryOpen: (sessionId: string, open: boolean) => void;
  setClaudeSentOpen: (sessionId: string, open: boolean) => void;
  setCoworkIdentity: (identity: CoworkIdentity) => void;
  setClaudeViewerId: (connectionId: string, viewerId: string) => void;
  markClaudeNoticeSeen: (sessionId: string) => void;
  /** Read, not changed: before the first change only. */
  loadClaudeSignIn: (status: ClaudeSignInStatus) => void;
  /** A person changed it. A key that comes into use lets sessions start.
   *  `saved` for a key that was just typed, which may look like the old one. */
  setClaudeSignIn: (status: ClaudeSignInStatus, saved?: boolean) => void;
  setClaudeLogin: (login: { manualUrl: string | null } | null) => void;
  setClaudeTerminalSignIn: (sessionId: string, on: boolean) => void;
  /** The one in `claudeLogin` could not start. */
  refuseClaudeLogin: () => void;
  /** Sessions of this machine that nobody was signed in for open again. */
  retrySignedOut: () => void;
  setClaudeKeyUnchecked: (sessionId: string, host: string | null) => void;
}

function without<T>(record: Record<string, T>, key: string): Record<string, T> {
  if (!(key in record)) return record;
  const next = { ...record };
  delete next[key];
  return next;
}

/** One that rests has no process: news of it is no sign that it could start. */
const staysSignedOut = (
  s: Pick<ClaudeSessionsSlice, "claudeSessionEnds">,
  { chat_session_id, resting }: LiveClaudeSession,
) => resting === true && s.claudeSessionEnds[chat_session_id]?.kind === "signed-out";

/** The ends of the sessions that go on once somebody is signed in here. */
function withoutSignedOut(ends: Record<string, ClaudeSessionEnd>): Record<string, ClaudeSessionEnd> {
  const kept = Object.entries(ends).filter(([, end]) => end.kind !== "signed-out" || end.isRemote);
  return kept.length === Object.keys(ends).length ? ends : Object.fromEntries(kept);
}

/** As far as anybody here can see: the key itself never comes here. */
export function isSameKey(a: SavedClaudeKey | null = null, b: SavedClaudeKey | null = null): boolean {
  return a?.last4 === b?.last4 && a?.base_url === b?.base_url && a?.check === b?.check;
}

/** A command or a list of files says nothing about the work. The host names no
 *  session by one, either. */
const saysNothing = (preview: string) => /^\s*([/!]|Attached files:|$)/.test(preview);

function withFirstPrompts(
  known: Record<string, string>,
  sessions: readonly LiveClaudeSession[],
): Record<string, string> {
  let next = known;
  for (const { chat_session_id: id, first_prompt, last_prompt } of sessions) {
    const told = [first_prompt?.preview, next[id], last_prompt?.preview];
    const first = told.find((preview) => preview && !saysNothing(preview));
    if (first && first !== next[id]) next = { ...next, [id]: first };
  }
  return next;
}

function withLastPrompts(
  known: Record<string, ClaudeLastPrompt>,
  prompts: readonly ClaudeLastPrompt[],
): Record<string, ClaudeLastPrompt> {
  let next = known;
  for (const prompt of prompts) {
    const last = next[prompt.workspace_id]?.sent_at_ms ?? -1;
    if (prompt.sent_at_ms > last) next = { ...next, [prompt.workspace_id]: prompt };
  }
  return next;
}

const lastPromptsOf = (sessions: readonly LiveClaudeSession[]): ClaudeLastPrompt[] =>
  sessions.flatMap(({ workspace_id, last_prompt: last }) =>
    last
      ? [{ workspace_id, sent_at_ms: last.at_ms, name: last.name, role: last.role, text: last.preview }]
      : [],
  );

/** Of a workspace that was put to sleep, Claude's end is no news: opening it
 *  goes on with the conversation instead of showing that it ended. */
function isAsleep(s: AppState, workspaceId: string | undefined): boolean {
  return s.workspaces.some((ws) => ws.id === workspaceId && ws.sleeping === true);
}

function workspaceOf(s: AppState, sessionId: string): string | undefined {
  return Object.values(s.sessionsByWorkspace)
    .flat()
    .find((session) => session.id === sessionId)?.workspace_id;
}

export const createClaudeSessionsSlice: StateCreator<AppState, [], [], ClaudeSessionsSlice> = (
  set,
) => ({
  claudeSessions: {},
  claudeSessionEnds: {},
  claudeSessionLastExit: {},
  claudeSeenDone: {},
  claudeFirstPrompts: {},
  claudeLastPrompts: {},
  claudeStopsAsked: {},
  claudeHistoryOpen: {},
  claudeSentOpen: {},
  coworkIdentity: null,
  claudeViewerIds: {},
  claudeNoticesSeen: {},
  claudeSignIn: null,
  claudeSignInChangedAt: 0,
  claudeKeyChangedAt: 0,
  claudeLogin: null,
  claudeLoginsRefused: 0,
  claudeTerminalSignIns: {},
  claudeKeyUnchecked: {},

  setClaudeLastPrompts: (prompts) =>
    set((s) => ({ claudeLastPrompts: withLastPrompts(s.claudeLastPrompts, prompts) })),

  applyClaudeSessionChanged: ({ remote_connection_id, ...payload }) =>
    set((s) => {
      const id = payload.chat_session_id;
      const connectionId = remote_connection_id ?? null;
      const workspace = s.workspaces.find((w) => w.id === payload.workspace_id);
      // Two machines can hold a copy of the same database, and so the same
      // ids. Only the one this window's workspace belongs to counts.
      if (workspace && (workspace.remote_connection_id ?? null) !== connectionId) return s;

      if (payload.state === undefined) {
        // Sharing changed while nothing runs here: no terminal to update.
        if (connectionId === null) return s;
        if (payload.shared) {
          return s.claudeSessionEnds[id]?.kind === "unshared"
            ? { claudeSessionEnds: without(s.claudeSessionEnds, id) }
            : s;
        }
        return {
          claudeSessions: without(s.claudeSessions, id),
          claudeSessionEnds: { ...s.claudeSessionEnds, [id]: { kind: "unshared" } },
        };
      }

      // Rust renames the process ids of paired machines, so they are only
      // comparable for sessions that run here.
      const isLocal = connectionId === null;
      if (payload.state === "exited") {
        const live = s.claudeSessions[id];
        if (isLocal && live && live.pty_id !== payload.pty_id) return s;
        const known = s.claudeSessionEnds[id];
        const by = payload.stopped_by;
        const byOther = !!by && by.id !== ownViewerId(s, { ...payload, connectionId });
        // The output channel may have told the exit code already.
        const end: ClaudeSessionEnd = byOther
          ? { kind: "exited", code: null, stoppedBy: by }
          : !live && known?.kind === "exited"
            ? known
            : { kind: "exited", code: null };
        const lastLines = payload.last_lines?.trimEnd();
        return {
          claudeSessions: without(s.claudeSessions, id),
          claudeSessionEnds: isAsleep(s, payload.workspace_id)
            ? without(s.claudeSessionEnds, id)
            : { ...s.claudeSessionEnds, [id]: lastLines ? { ...end, lastLines } : end },
          claudeSessionLastExit: isLocal
            ? { ...s.claudeSessionLastExit, [id]: payload.pty_id }
            : s.claudeSessionLastExit,
        };
      }

      if (isLocal && s.claudeSessionLastExit[id] === payload.pty_id) return s;
      return {
        claudeSessions: { ...s.claudeSessions, [id]: { ...payload, connectionId } },
        sessionHolders: withHolders(s.sessionHolders, [payload]),
        claudeFirstPrompts: withFirstPrompts(s.claudeFirstPrompts, [payload]),
        claudeLastPrompts: withLastPrompts(s.claudeLastPrompts, lastPromptsOf([payload])),
        claudeSessionEnds: staysSignedOut(s, payload)
          ? s.claudeSessionEnds
          : without(s.claudeSessionEnds, id),
        // It runs again, so the stop is history.
        claudeStopsAsked:
          id in s.claudeSessionEnds ? without(s.claudeStopsAsked, id) : s.claudeStopsAsked,
      };
    }),

  replaceClaudeSessions: (connectionId, sessions) =>
    set((s) => {
      const kept = Object.entries(s.claudeSessions).filter(
        ([, entry]) => entry.connectionId !== connectionId,
      );
      const running = sessions.filter((session) => session.state !== "exited");
      const ends = { ...s.claudeSessionEnds };
      for (const session of running) {
        if (!staysSignedOut(s, session)) delete ends[session.chat_session_id];
      }
      return {
        claudeSessions: Object.fromEntries([
          ...kept,
          ...running.map((session) => [session.chat_session_id, { ...session, connectionId }]),
        ]),
        sessionHolders: withHolders(s.sessionHolders, running),
        claudeFirstPrompts: withFirstPrompts(s.claudeFirstPrompts, running),
        claudeLastPrompts: withLastPrompts(s.claudeLastPrompts, lastPromptsOf(running)),
        claudeSessionEnds: ends,
      };
    }),

  endClaudeSession: (sessionId, end) =>
    set((s) => {
      const live = s.claudeSessions[sessionId];
      const known = s.claudeSessionEnds[sessionId];
      const told =
        end.kind === "exited" && known?.kind === "exited" && known.stoppedBy
          ? known
          : end.kind === "exited" && s.claudeStopsAsked[sessionId]
            ? { ...end, code: null }
            : end.kind === "exited" && !live && known?.kind === "exited" && known.lastLines
              ? { ...end, lastLines: known.lastLines }
              : end;
      return {
        claudeSessions: without(s.claudeSessions, sessionId),
        claudeSessionEnds:
          told.kind === "exited" && isAsleep(s, live?.workspace_id ?? workspaceOf(s, sessionId))
            ? without(s.claudeSessionEnds, sessionId)
            : { ...s.claudeSessionEnds, [sessionId]: told },
        claudeSessionLastExit:
          live && live.connectionId === null && end.kind === "exited"
            ? { ...s.claudeSessionLastExit, [sessionId]: live.pty_id }
            : s.claudeSessionLastExit,
      };
    }),

  clearClaudeSessionEnd: (sessionId) =>
    set((s) => ({
      claudeSessionEnds: without(s.claudeSessionEnds, sessionId),
      claudeStopsAsked: without(s.claudeStopsAsked, sessionId),
    })),

  markClaudeDoneSeen: (sessionId) =>
    set((s) => {
      const waiting = s.claudeSessions[sessionId]?.waiting;
      if (waiting?.reason !== "done" || s.claudeSeenDone[sessionId] === waiting.since_ms) return s;
      return { claudeSeenDone: { ...s.claudeSeenDone, [sessionId]: waiting.since_ms } };
    }),

  setClaudeStopAsked: (sessionId, asked) =>
    set((s) => ({
      claudeStopsAsked: asked
        ? { ...s.claudeStopsAsked, [sessionId]: true }
        : without(s.claudeStopsAsked, sessionId),
    })),

  setClaudeHistoryOpen: (sessionId, open) =>
    set((s) => ({
      claudeHistoryOpen: open
        ? { ...s.claudeHistoryOpen, [sessionId]: true }
        : without(s.claudeHistoryOpen, sessionId),
    })),

  setClaudeSentOpen: (sessionId, open) =>
    set((s) => ({
      claudeSentOpen: open
        ? { ...s.claudeSentOpen, [sessionId]: true }
        : without(s.claudeSentOpen, sessionId),
    })),

  setCoworkIdentity: (coworkIdentity) => set({ coworkIdentity }),

  markClaudeNoticeSeen: (sessionId) =>
    set((s) => ({ claudeNoticesSeen: { ...s.claudeNoticesSeen, [sessionId]: true } })),

  loadClaudeSignIn: (claudeSignIn) =>
    set((s) => (s.claudeSignInChangedAt ? s : { claudeSignIn })),

  setClaudeSignIn: (claudeSignIn, saved = false) =>
    set((s) => {
      // The same comes twice, as an answer and as an event.
      const isSame = isSameKey(s.claudeSignIn?.saved, claudeSignIn.saved);
      return {
        claudeSignIn,
        claudeSignInChangedAt: Date.now(),
        claudeKeyChangedAt: saved || !isSame ? Date.now() : s.claudeKeyChangedAt,
        claudeKeyUnchecked: isSame ? s.claudeKeyUnchecked : {},
        claudeSessionEnds: claudeSignIn.in_use
          ? withoutSignedOut(s.claudeSessionEnds)
          : s.claudeSessionEnds,
      };
    }),

  setClaudeLogin: (claudeLogin) => set({ claudeLogin }),

  setClaudeTerminalSignIn: (sessionId, on) =>
    set((s) => {
      const { [sessionId]: _, ...others } = s.claudeTerminalSignIns;
      return { claudeTerminalSignIns: on ? { ...others, [sessionId]: true } : others };
    }),

  refuseClaudeLogin: () =>
    set((s) => ({ claudeLogin: null, claudeLoginsRefused: s.claudeLoginsRefused + 1 })),

  retrySignedOut: () => set((s) => ({ claudeSessionEnds: withoutSignedOut(s.claudeSessionEnds) })),

  setClaudeKeyUnchecked: (sessionId, host) =>
    set((s) => ({
      claudeKeyUnchecked: host
        ? { ...s.claudeKeyUnchecked, [sessionId]: host }
        : without(s.claudeKeyUnchecked, sessionId),
    })),

  setClaudeViewerId: (connectionId, viewerId) =>
    set((s) =>
      s.claudeViewerIds[connectionId] === viewerId
        ? s
        : { claudeViewerIds: { ...s.claudeViewerIds, [connectionId]: viewerId } },
    ),
});

/** The live session of a chat, or undefined while Claude isn't running (or,
 *  for a paired machine, isn't shared). */
export const selectClaudeSession =
  (sessionId: string | null) =>
  (s: AppState): ClaudeSessionEntry | undefined =>
    sessionId === null ? undefined : s.claudeSessions[sessionId];

/** What `clearRemoteData` removes when a paired machine disconnects. */
export function clearedClaudeSessions(
  s: AppState,
  connectionId: string,
): Pick<ClaudeSessionsSlice, "claudeSessions" | "claudeSessionEnds"> {
  const gone = new Set(
    s.workspaces
      .filter((w) => w.remote_connection_id === connectionId)
      .flatMap((w) => (s.sessionsByWorkspace[w.id] ?? []).map((session) => session.id)),
  );
  return {
    claudeSessions: Object.fromEntries(
      Object.entries(s.claudeSessions).filter(([, e]) => e.connectionId !== connectionId),
    ),
    claudeSessionEnds: Object.fromEntries(
      Object.entries(s.claudeSessionEnds).filter(([id]) => !gone.has(id)),
    ),
  };
}
