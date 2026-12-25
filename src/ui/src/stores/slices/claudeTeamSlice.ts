import type { StateCreator } from "zustand";
import type { ClaudeOverview } from "../../types/claudeOverview";
import type { SessionTagged, TeamMember } from "../../types/claudeTeam";
import type { AppState } from "../useAppStore";

/** How a session's history was being looked at. */
export interface ActivityView {
  query: string;
  filter: "all" | "messages" | "decisions";
  /** A `personKey`, or null for everybody. */
  person: string | null;
  /** Null: nobody chose, so a lead shows those of its sessions too. */
  withChildren: boolean | null;
}

/** One place in a conversation. An entry of the chat, or a message known only
 *  by what the machine recorded when it was sent. */
export type ClaudePlace = { sessionId: string } & (
  | { entryId: string; message?: undefined; tag?: undefined }
  | { entryId?: undefined; message: SentMessage; tag?: undefined }
  /** The first line of what somebody was tagged with. */
  | { entryId?: undefined; message?: undefined; tag: string }
);

export interface SentMessage {
  /** Claude's own id of it, when known. */
  promptId: string | null;
  text: string;
  atMs: number;
}

/** A lead session that somebody was describing. */
export interface LeadDraft {
  work: string;
  /** Who takes part, by viewer id, and what each one is asked about. */
  people: Record<string, { asked: boolean; about: string }>;
  /** Null: it follows whether somebody takes part. */
  remote: boolean | null;
}

/** What is shared as a whole, new sessions included. */
export interface RemoteScopes {
  workspaces: string[];
  projects: string[];
}

/** This machine among the paired ones. */
export const THIS_MACHINE = "local";

/** The people on each machine and what each Claude session has going on. */
export interface ClaudeTeamSlice {
  /** By connection id, or `THIS_MACHINE`. Missing while a machine hasn't
   *  told, or can't. */
  claudeTeams: Record<string, TeamMember[]>;
  /** What stands for people instead of their initials, by `personKey`. Kept
   *  while nobody follows a team: their dots are in many places. */
  personEmojis: Record<string, string>;
  claudeOverviews: Record<string, ClaudeOverview>;
  /** A place in a conversation somebody wants to see. The chat of that
   *  session goes there and clears it. */
  claudePlaceAsked: ClaudePlace | null;
  /** By session, for as long as the app runs. */
  claudeActivityViews: Record<string, ActivityView>;
  /** Sessions where this person is tagged and hasn't looked yet, with their
   *  workspace. */
  claudeTagged: Record<string, string>;
  /** Tags to tell about, oldest first, one for each session. */
  claudeTagNotices: SessionTagged[];
  /** Null when this machine can't share more than single sessions. */
  remoteScopes: RemoteScopes | null;
  /** Kept while its dialog is closed, until the session starts. */
  leadDraft: LeadDraft;

  setClaudeTeam: (connectionId: string | null, members: TeamMember[] | null) => void;
  setClaudeOverview: (sessionId: string, overview: ClaudeOverview | null) => void;
  askForClaudePlace: (place: ClaudePlace | null) => void;
  updateActivityView: (sessionId: string, change: Partial<ActivityView>) => void;
  setClaudeTagged: (sessionId: string, workspaceId: string | null) => void;
  addTagNotice: (notice: SessionTagged) => void;
  removeTagNotice: (sessionId: string) => void;
  updateLeadDraft: (change: Partial<LeadDraft>) => void;
  setRemoteScopes: (scopes: RemoteScopes | null) => void;
  setRemoteScope: (kind: keyof RemoteScopes, id: string, on: boolean) => void;
}

export const NEW_LEAD_DRAFT: LeadDraft = { work: "", people: {}, remote: null };

export const NEW_ACTIVITY_VIEW: ActivityView = {
  query: "",
  filter: "all",
  person: null,
  withChildren: null,
};

function withKey<T>(record: Record<string, T>, key: string, value: T | null): Record<string, T> {
  if (value !== null) return { ...record, [key]: value };
  if (!(key in record)) return record;
  const next = { ...record };
  delete next[key];
  return next;
}

/** A person wherever only their name and colour are known. */
export function personKey(name: string, color: number | null | undefined): string {
  return `${color ?? ""} ${name}`;
}

/** The same object while nothing changed. */
function withEmojis(
  before: Record<string, string>,
  members: TeamMember[] | null,
): Record<string, string> {
  let next = before;
  for (const { name, color, emoji } of members ?? []) {
    const key = personKey(name, color);
    if (emoji === next[key]) continue;
    if (next === before) next = { ...before };
    if (emoji) next[key] = emoji;
    else delete next[key];
  }
  return next;
}

export const createClaudeTeamSlice: StateCreator<AppState, [], [], ClaudeTeamSlice> = (set) => ({
  claudeTeams: {},
  personEmojis: {},
  claudeOverviews: {},
  claudePlaceAsked: null,
  claudeActivityViews: {},
  claudeTagged: {},
  claudeTagNotices: [],
  remoteScopes: null,
  leadDraft: NEW_LEAD_DRAFT,

  setClaudeTeam: (connectionId, members) =>
    set((s) => ({
      claudeTeams: withKey(s.claudeTeams, connectionId ?? THIS_MACHINE, members),
      personEmojis: withEmojis(s.personEmojis, members),
    })),
  setClaudeOverview: (sessionId, overview) =>
    set((s) => ({ claudeOverviews: withKey(s.claudeOverviews, sessionId, overview) })),
  askForClaudePlace: (claudePlaceAsked) => set({ claudePlaceAsked }),
  updateActivityView: (sessionId, change) =>
    set((s) => ({
      claudeActivityViews: {
        ...s.claudeActivityViews,
        [sessionId]: { ...(s.claudeActivityViews[sessionId] ?? NEW_ACTIVITY_VIEW), ...change },
      },
    })),
  setClaudeTagged: (sessionId, workspaceId) =>
    set((s) => {
      if ((s.claudeTagged[sessionId] ?? null) === workspaceId) return s;
      return { claudeTagged: withKey(s.claudeTagged, sessionId, workspaceId) };
    }),
  addTagNotice: (notice) =>
    set((s) => ({
      claudeTagNotices: [
        ...s.claudeTagNotices.filter((n) => n.chat_session_id !== notice.chat_session_id),
        notice,
      ],
    })),
  removeTagNotice: (sessionId) =>
    set((s) =>
      s.claudeTagNotices.some((n) => n.chat_session_id === sessionId)
        ? { claudeTagNotices: s.claudeTagNotices.filter((n) => n.chat_session_id !== sessionId) }
        : s,
    ),
  updateLeadDraft: (change) => set((s) => ({ leadDraft: { ...s.leadDraft, ...change } })),
  setRemoteScopes: (remoteScopes) => set({ remoteScopes }),
  setRemoteScope: (kind, id, on) =>
    set((s) => {
      if (!s.remoteScopes || s.remoteScopes[kind].includes(id) === on) return s;
      const ids = s.remoteScopes[kind];
      return {
        remoteScopes: {
          ...s.remoteScopes,
          [kind]: on ? [...ids, id] : ids.filter((other) => other !== id),
        },
      };
    }),
});
