import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { useAppStore } from "../stores/useAppStore";
import type { ChatSession } from "../types";

export function useChatSessionCreatedEvent() {
  useEffect(() => {
    const unlisten = listen<ChatSession>("chat-session-created", (event) => {
      const store = useAppStore.getState();
      // A second time: Claude opened it, but it could not start.
      if (event.payload.status === "Archived") store.removeChatSession(event.payload.id);
      else store.addChatSession(event.payload);
    });

    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);
}
