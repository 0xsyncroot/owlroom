import { listen, type Event, type UnlistenFn } from "@tauri-apps/api/event";
import type { DragDropEvent } from "@tauri-apps/api/webview";

// Each `listen` and each end of one is a call to Rust. What every session
// listens to while it is shown is registered once here and handed on, so that
// another session needs no call for it.

type Handler = (event: Event<unknown>) => void;

interface Channel {
  handlers: Set<Handler>;
  registered: Promise<UnlistenFn>;
}
const channels = new Map<string, Channel>();

function subscribe(
  name: string,
  handler: Handler,
  register: (tell: Handler) => Promise<UnlistenFn>,
): Promise<UnlistenFn> {
  let channel = channels.get(name);
  if (!channel) {
    const handlers = new Set<Handler>();
    const registered = register((event) => {
      for (const tell of [...handlers]) tell(event);
    });
    channel = { handlers, registered };
    channels.set(name, channel);
  }
  const { handlers, registered } = channel;
  handlers.add(handler);
  const stop = () => {
    handlers.delete(handler);
    if (handlers.size > 0 || channels.get(name)?.handlers !== handlers) return;
    channels.delete(name);
    void registered.then((unlisten) => unlisten());
  };
  return registered.then(
    () => stop,
    (error) => {
      handlers.delete(handler);
      if (channels.get(name)?.handlers === handlers) channels.delete(name);
      throw error;
    },
  );
}

/** As `listen`, with one registration for all who listen to `name`. */
export function sharedListen<T>(
  name: string,
  handler: (event: Event<T>) => void,
): Promise<UnlistenFn> {
  return subscribe(name, handler as Handler, (tell) => listen<unknown>(name, tell));
}

/** Files that are dragged over the window. Fails in a plain web page. */
export function listenToDraggedFiles(
  handler: (event: Event<DragDropEvent>) => void,
): Promise<UnlistenFn> {
  return subscribe("drag and drop", handler as Handler, async (tell) => {
    const { getCurrentWebview } = await import("@tauri-apps/api/webview");
    return getCurrentWebview().onDragDropEvent(tell);
  });
}
