import type { StateCreator } from "zustand";
import type { SessionAgent } from "../../types/claudeSession";
import type { ModelChoice, SessionModels } from "../../types/sessionOffers";
import type { AppState } from "../useAppStore";

/** The models of one agent in one workspace: the program, its settings and
 *  its account are the same there. */
export interface KnownModels {
  /** Null until it has answered once. */
  offers: Pick<SessionModels, "models" | "usual"> | null;
  atMs: number;
  loading: boolean;
  /** The last question had no answer. */
  failed: boolean;
}

export const modelsKey = (workspaceId: string, agent: SessionAgent) => `${agent}:${workspaceId}`;

/** What the programs of the sessions offer. */
export interface SessionOffersSlice {
  /** By [`modelsKey`]. */
  sessionModels: Record<string, KnownModels>;
  /** The model that was chosen for a session of Codex or Antigravity. By chat
   *  session id. */
  sessionModelChoices: Record<string, ModelChoice & { agent: SessionAgent }>;
  setSessionModels: (key: string, known: Partial<KnownModels>) => void;
  setSessionModelChoice: (sessionId: string, agent: SessionAgent, choice: ModelChoice) => void;
}

const NOTHING_KNOWN: KnownModels = { offers: null, atMs: 0, loading: false, failed: false };

export const createSessionOffersSlice: StateCreator<AppState, [], [], SessionOffersSlice> = (set) => ({
  sessionModels: {},
  sessionModelChoices: {},
  setSessionModels: (key, known) =>
    set((s) => ({
      sessionModels: {
        ...s.sessionModels,
        [key]: { ...(s.sessionModels[key] ?? NOTHING_KNOWN), ...known },
      },
    })),
  setSessionModelChoice: (sessionId, agent, choice) =>
    set((s) => ({
      sessionModelChoices: { ...s.sessionModelChoices, [sessionId]: { ...choice, agent } },
    })),
});
