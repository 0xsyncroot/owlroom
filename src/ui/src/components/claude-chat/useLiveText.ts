import { useCallback, useSyncExternalStore } from "react";
import { useAppStore } from "../../stores/useAppStore";

/** Between two pictures of the text while Claude writes. */
const PAUSE_MS = 80;
const LONGEST_PAUSE_MS = 1000;
/** A picture is followed by at least this many times as long without one: a
 *  computer that is slow, or busy, or has no graphics card shows the text in
 *  bigger steps, and the rest of the app stays quick. */
const REST = 3;

export function pauseAfter(cost: number): number {
  return Math.min(LONGEST_PAUSE_MS, Math.max(PAUSE_MS, cost * REST));
}

/** Not in the frame itself, so what the frame costs is over by then. */
function afterFrame(done: () => void): void {
  requestAnimationFrame(() => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = () => {
      port1.close();
      done();
    };
    port2.postMessage(null);
  });
}

const liveText = (sessionId: string) =>
  useAppStore.getState().claudeChats[sessionId]?.live?.text ?? "";

/** Tells of new text at once, and then as often as the computer can draw it. */
export function subscribeLiveText(sessionId: string, listener: () => void): () => void {
  let drawn = liveText(sessionId);
  let busy = false;
  let ended = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const draw = () => {
    // No frame comes in a hidden window, and nobody sees the text.
    if (ended || busy || document.visibilityState === "hidden") return;
    const text = liveText(sessionId);
    if (text === drawn) return;
    drawn = text;
    busy = true;
    const start = performance.now();
    listener();
    afterFrame(() => {
      if (ended) return;
      timer = setTimeout(() => {
        busy = false;
        draw();
      }, pauseAfter(performance.now() - start));
    });
  };

  const stopStore = useAppStore.subscribe(draw);
  document.addEventListener("visibilitychange", draw);
  return () => {
    ended = true;
    clearTimeout(timer);
    stopStore();
    document.removeEventListener("visibilitychange", draw);
  };
}

/** The text Claude is writing right now. */
export function useLiveText(sessionId: string): string {
  const subscribe = useCallback(
    (listener: () => void) => subscribeLiveText(sessionId, listener),
    [sessionId],
  );
  return useSyncExternalStore(subscribe, () => liveText(sessionId));
}
