import { useEffect, useRef, useState, type RefObject } from "react";
import { getHotkeyPlatform } from "../../../hotkeys/platform";
import { listenToDraggedFiles } from "../../../services/tauri/sharedListen";
import { isOver } from "./isOver";

interface Dropped {
  /** From the app's window: where they are. */
  onPaths: (paths: string[]) => void;
  /** From a plain web page: the files themselves. */
  onFiles?: (files: File[]) => void;
}

/**
 * Files dropped on `ref` while `active`. Returns whether some are being
 * dragged over it. The app's window gets the drag from the system and the page
 * hears nothing of it; the page's own events are for when that isn't so.
 */
export function useFileDrop(
  ref: RefObject<HTMLElement | null>,
  active: boolean,
  dropped: Dropped,
): boolean {
  const [over, setOver] = useState(false);
  const latest = useRef(dropped);
  useEffect(() => {
    latest.current = dropped;
  });

  useEffect(() => {
    if (!active) return;
    let gone = false;
    let native = false;
    const stop: (() => void)[] = [() => setOver(false)];

    void import("@tauri-apps/api/webview")
      .then(async ({ getCurrentWebview }) => {
        const webview = getCurrentWebview();
        let view = { width: 0, height: 0 };
        const hits = async (position: { x: number; y: number }, fresh: boolean) => {
          if (fresh || !view.width) view = await webview.size();
          const box = ref.current?.getBoundingClientRect();
          return (
            !!box &&
            isOver(
              position,
              view,
              window.devicePixelRatio || 1,
              getHotkeyPlatform(),
              document.documentElement.getBoundingClientRect(),
              box,
            )
          );
        };
        let turn = 0;
        const unlisten = await listenToDraggedFiles(async ({ payload }) => {
          const mine = ++turn;
          if (payload.type === "leave") return setOver(false);
          const inside = await hits(payload.position, payload.type !== "over");
          if (gone) return;
          if (payload.type === "drop") {
            setOver(false);
            if (inside && payload.paths.length > 0) latest.current.onPaths(payload.paths);
          } else if (mine === turn) setOver(inside);
        });
        if (gone) return unlisten();
        native = true;
        stop.push(unlisten);
      })
      .catch((error) => console.error("Files can only be dropped as in a web page:", error));

    const carries = (e: DragEvent) => !native && !!e.dataTransfer?.types.includes("Files");
    const inside = (e: Event) => !!ref.current?.contains(e.target as Node);
    const drag = (e: DragEvent) => {
      if (!carries(e)) return;
      // The web view would open the file instead.
      e.preventDefault();
      setOver(inside(e));
    };
    const leave = (e: DragEvent) => {
      if (carries(e) && !e.relatedTarget) setOver(false);
    };
    const drop = (e: DragEvent) => {
      if (!carries(e)) return;
      e.preventDefault();
      setOver(false);
      const files = Array.from(e.dataTransfer?.files ?? []);
      if (inside(e) && files.length > 0) latest.current.onFiles?.(files);
    };
    const events = { dragenter: drag, dragover: drag, dragleave: leave, drop } as const;
    for (const [name, listener] of Object.entries(events)) {
      document.addEventListener(name as "drop", listener);
      stop.push(() => document.removeEventListener(name as "drop", listener));
    }
    return () => {
      gone = true;
      for (const undo of stop) undo();
    };
  }, [active, ref]);

  return over;
}
