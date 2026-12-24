import { useState } from "react";
import { useAppStore } from "../../stores/useAppStore";
import { useChatSurface } from "./chatSurface";

const NONE: string[] = [];

/** Whether a part of the conversation is open. Stays so while the person is in
 *  another session. */
export function useOpened(id: string): [open: boolean, setOpen: (open: boolean) => void] {
  const { sessionId } = useChatSurface();
  const [open, setOpen] = useState(
    () => useAppStore.getState().claudePlaces[sessionId]?.opened.includes(id) ?? false,
  );
  return [
    open,
    (next) => {
      setOpen(next);
      const store = useAppStore.getState();
      const others = (store.claudePlaces[sessionId]?.opened ?? NONE).filter((other) => other !== id);
      store.updateClaudePlace(sessionId, { opened: next ? [...others, id] : others });
    },
  ];
}
