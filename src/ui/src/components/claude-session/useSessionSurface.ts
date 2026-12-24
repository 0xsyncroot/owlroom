import { useEffect, useState, type RefObject } from "react";
import { getAppSetting } from "../../services/tauri";
import { remoteConnectionForSession } from "../../services/tauri/remoteRouting";
import { useAppStore } from "../../stores/useAppStore";
import type { AgentBackendConfig } from "../../services/tauri/agentBackends";
import { resolveNewChatDefaultModel } from "../chat/newChatMenuModel";
import { resolveSessionHarness } from "../chat/resolveSessionHarness";

/** What the main pane shows for a session: Claude's own terminal, or the
 *  chat of another agent. `loading` until its agent is known. */
export type SessionSurface = "loading" | "terminal" | "chat";

const CLAUDE_BACKEND_ID = "anthropic";

export function resolveSessionSurface(args: {
  sessionId: string | null;
  provider: string | undefined;
  agentBackends: AgentBackendConfig[];
  defaultAgentBackendId: string;
  /** The machine that runs it said it belongs to another agent. */
  otherAgent: boolean;
  /** Its Claude is running. */
  live: boolean;
}): SessionSurface {
  const { sessionId, provider, agentBackends, defaultAgentBackendId, otherAgent, live } = args;
  if (!sessionId || otherAgent) return "chat";
  if (live) return "terminal";
  if (!provider) return "loading";
  if (provider === CLAUDE_BACKEND_ID) return "terminal";
  const harness = resolveSessionHarness({
    sessionId,
    selectedModelProvider: { [sessionId]: provider },
    agentBackends,
    defaultAgentBackendId,
  });
  return harness === "claude_code" ? "terminal" : "chat";
}

/**
 * Which of the two a session opens. Its agent is a saved setting that the
 * message box used to load, so this loads it when nothing did yet. Only
 * the agent: the model of a Claude terminal is Claude's own business.
 */
export function useSessionSurface(sessionId: string | null): SessionSurface {
  const provider = useAppStore((s) => (sessionId ? s.selectedModelProvider[sessionId] : undefined));
  const agentBackends = useAppStore((s) => s.agentBackends);
  const defaultAgentBackendId = useAppStore((s) => s.defaultAgentBackendId);
  const otherAgent = useAppStore(
    (s) => !!sessionId && s.claudeSessionEnds[sessionId]?.kind === "other-agent",
  );
  const live = useAppStore((s) => !!sessionId && sessionId in s.claudeSessions);

  useEffect(() => {
    if (!sessionId || provider) return;
    let cancelled = false;
    const read = (key: string) => getAppSetting(key).catch(() => null);
    void Promise.all([read(`model_provider:${sessionId}`), read("default_agent_backend")]).then(
      ([saved, defaultBackend]) => {
        const store = useAppStore.getState();
        if (cancelled || store.selectedModelProvider[sessionId]) return;
        // The default agent of this machine says nothing about a session on
        // another. Try its terminal: the other machine knows better.
        const fallback = remoteConnectionForSession(sessionId)
          ? CLAUDE_BACKEND_ID
          : resolveNewChatDefaultModel(null, defaultBackend).provider;
        store.setSelectedModelProvider(sessionId, saved ?? fallback);
      },
    );
    return () => {
      cancelled = true;
    };
  }, [sessionId, provider]);

  return resolveSessionSurface({
    sessionId,
    provider,
    agentBackends,
    defaultAgentBackendId,
    otherAgent,
    live,
  });
}

/**
 * A ref that is a new object for each view. Hooks that attach listeners to
 * `ref.current` do it once per ref, so they need a new one when the element
 * they watch is replaced by another view's.
 */
export function useRefForView<T>(view: string): RefObject<T | null> {
  const [held, setHeld] = useState<{ view: string; ref: RefObject<T | null> }>(() => ({
    view,
    ref: { current: null },
  }));
  if (held.view === view) return held.ref;
  const next = { view, ref: { current: null } };
  setHeld(next);
  return next.ref;
}
