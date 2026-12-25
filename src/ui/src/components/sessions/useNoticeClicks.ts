import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { takeClickedNotice, type ClickedNotice } from "../../services/tauri/notices";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import { openSession } from "./sessionActions";

/** The machine that has the session may still be on its way. */
const WAITS_MS = 60_000;

/** Open it now, or once it is there. Nobody who does something else meanwhile
 *  is taken away from it. Returns what ends the waiting. */
function openWhenThere({ workspace_id: workspaceId, chat_session_id: sessionId }: ClickedNotice) {
  const isThere = (s: AppState) => s.workspaces.some((w) => w.id === workspaceId);
  if (isThere(useAppStore.getState())) {
    openSession(workspaceId, sessionId);
    return () => {};
  }
  const stop = () => {
    clearTimeout(timer);
    unsubscribe();
    window.removeEventListener("pointerdown", stop, true);
    window.removeEventListener("keydown", stop, true);
  };
  const timer = setTimeout(stop, WAITS_MS);
  const unsubscribe = useAppStore.subscribe((s, before) => {
    if (s.workspaces === before.workspaces || !isThere(s)) return;
    stop();
    openSession(workspaceId, sessionId);
  });
  window.addEventListener("pointerdown", stop, true);
  window.addEventListener("keydown", stop, true);
  return stop;
}

/** A click on a notice of the system opens the session that it is about.
 *  Notices outlive an app: the click may have started this one, and what an
 *  old one is about may be gone. */
export function useNoticeClicks(): void {
  useEffect(() => {
    let isOver = false;
    let stop = () => {};
    const open = async () => {
      const clicked = await takeClickedNotice();
      if (!clicked || isOver) return;
      stop();
      stop = openWhenThere(clicked);
    };
    const report = (error: unknown) => console.error("Failed to open what a notice is about:", error);
    const listening = listen("notice-clicked", () => void open().catch(report));
    void listening.then(open).catch(report);
    return () => {
      isOver = true;
      stop();
      void listening.then((unlisten) => unlisten());
    };
  }, []);
}
