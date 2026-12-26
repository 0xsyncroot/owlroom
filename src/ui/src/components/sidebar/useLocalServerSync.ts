import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import i18n from "../../i18n";
import { getLocalServerStatus, type LocalServerInfo } from "../../services/tauri/localServer";
import { useAppStore } from "../../stores/useAppStore";

function show({ running, connection_string }: LocalServerInfo): void {
  const store = useAppStore.getState();
  store.setLocalServerRunning(running);
  store.setLocalServerConnectionString(connection_string);
}

/** App-level: whether this machine is shared. When it was so as the app
 *  ended, Rust shares it again and tells when that is done. */
export function useLocalServerSync(): void {
  useEffect(() => {
    const listener = listen<LocalServerInfo & { error: string | null }>("local-server-changed", ({ payload }) => {
      show(payload);
      if (payload.error === null) return;
      useAppStore.getState().addToast(i18n.t("sidebar:start_server_failed", { error: payload.error }));
    });
    listener
      .then(getLocalServerStatus)
      .then(show)
      .catch((error) => console.error("Failed to load local server status:", error));
    return () => {
      void listener.then((unlisten) => unlisten());
    };
  }, []);
}
