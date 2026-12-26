import { useEffect, useMemo, useSyncExternalStore } from "react";
import { subscribeSecond } from "../../hooks/useNow";
import { useAppStore } from "../../stores/useAppStore";
import { useSessionAgent } from "../claude-session/sessionAgent";
import { loadSessionAgents } from "../claude-session/switchAgent";
import type { ShownChat } from "./chatState";
import { cardMoments, dockCard, type DockCard, type DockState } from "./dockCards";

const nothing = () => () => {};
const NONE: readonly string[] = [];

/** The last of these moments that is over, or 0. Only that draws anew, not
 *  every second until then. */
function useLastPassed(moments: number[]): number {
  const passed = () => Math.max(0, ...moments.filter((ms) => ms <= Date.now()));
  const waits = moments.some((ms) => ms > Date.now());
  return useSyncExternalStore(waits ? subscribeSecond : nothing, passed);
}

/** What stands above the message box of a session, see `dockCard`. */
export function useDockCard({
  sessionId,
  isRemote,
  chat,
  ...shown
}: {
  sessionId: string;
  isRemote: boolean;
  chat: ShownChat;
} & Pick<DockState, "asks" | "ended" | "started" | "working">): DockCard | null {
  const holder = useSessionAgent(sessionId);
  const agents = useAppStore((s) => s.sessionAgents[sessionId] ?? null);
  const asked = useAppStore((s) => s.sessionSwitchAsked[sessionId] ?? null);
  const closed = useAppStore((s) => s.sessionCardsClosed[sessionId] ?? NONE);
  const limit = chat.limit ?? null;
  const now = useLastPassed(useMemo(() => cardMoments(limit, agents), [limit, agents]));

  // The answer changes with each of these, also in other sessions.
  const limitKey = limit && `${limit.until_ms ?? ""}:${limit.one_model ?? ""}`;
  useEffect(() => {
    if (!isRemote) void loadSessionAgents(sessionId);
  }, [sessionId, isRemote, holder, limitKey, now]);

  // Only as told by the conversation itself, not while it still loads.
  const limitIsOver = chat.status === "ready" && !limit;
  useEffect(() => {
    if (limitIsOver) useAppStore.getState().forgetClosedLimits(sessionId);
  }, [limitIsOver, sessionId]);

  return dockCard({
    ...shown,
    side: !!chat.side,
    holder,
    isRemote,
    asked,
    limit,
    model: chat.model,
    agents,
    closed,
    now,
  });
}
