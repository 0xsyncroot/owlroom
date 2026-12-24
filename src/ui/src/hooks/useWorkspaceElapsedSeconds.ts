import { useCallback, useEffect, useSyncExternalStore } from "react";
import { useAppStore } from "../stores/useAppStore";
import { subscribeSecond } from "./useNow";

const notRunning = () => () => {};

export function useWorkspaceElapsedSeconds(
  workspaceId: string | null | undefined,
  isRunning: boolean,
): number {
  const promptStartTime = useAppStore((s) =>
    workspaceId ? s.promptStartTime[workspaceId] ?? null : null,
  );
  const setPromptStartTime = useAppStore((s) => s.setPromptStartTime);
  const active = Boolean(workspaceId) && isRunning;

  useEffect(() => {
    if (workspaceId && active && promptStartTime == null) {
      setPromptStartTime(workspaceId, Date.now());
    }
  }, [active, promptStartTime, setPromptStartTime, workspaceId]);

  const read = useCallback(
    () =>
      active && promptStartTime != null
        ? Math.max(0, Math.floor((Date.now() - promptStartTime) / 1000))
        : 0,
    [active, promptStartTime],
  );
  return useSyncExternalStore(active ? subscribeSecond : notRunning, read);
}
