import { invoke } from "@tauri-apps/api/core";

export interface ClickedNotice {
  workspace_id: string;
  chat_session_id: string;
}

/** What the notice of the system was about that the person clicked last. Each
 *  click is given out once. */
export function takeClickedNotice(): Promise<ClickedNotice | null> {
  return invoke("take_clicked_notice");
}
