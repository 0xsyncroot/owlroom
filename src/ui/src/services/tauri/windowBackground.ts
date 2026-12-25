import { invoke } from "@tauri-apps/api/core";

/** The colour of the window before its page has drawn anything, `#rrggbb`. */
export function setWindowBackground(color: string): Promise<void> {
  return invoke("set_window_background", { color });
}
