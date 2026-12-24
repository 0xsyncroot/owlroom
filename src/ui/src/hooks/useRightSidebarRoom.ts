import { useEffect } from "react";
import { useAppStore } from "../stores/useAppStore";
import { RIGHT_SIDEBAR_ROOM } from "../utils/rightSidebar";

/** Opens and closes the right panel with the window's width, until somebody
 *  does it by hand. */
export function useRightSidebarRoom(): void {
  useEffect(() => {
    const room = window.matchMedia?.(RIGHT_SIDEBAR_ROOM);
    if (!room) return;
    const follow = () => {
      if (!useAppStore.getState().rightSidebarChosen) {
        useAppStore.setState({ rightSidebarVisible: room.matches });
      }
    };
    room.addEventListener("change", follow);
    return () => room.removeEventListener("change", follow);
  }, []);
}
