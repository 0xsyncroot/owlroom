import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { useAppStore } from "../../stores/useAppStore";
import { openSession } from "./sessionActions";

/** A click on a notice of the system opens the session that it is about.
 *  Notices outlive an app: what an old one is about may be gone. */
export function useNoticeClicks(): void {
  useEffect(() => {
    const listening = listen<[workspaceId: string, sessionId: string]>(
      "notice-open-session",
      ({ payload: [workspaceId, sessionId] }) => {
        const { workspaces } = useAppStore.getState();
        if (workspaces.some((w) => w.id === workspaceId)) openSession(workspaceId, sessionId);
      },
    );
    return () => void listening.then((unlisten) => unlisten());
  }, []);
}
