import { invoke } from "@tauri-apps/api/core";
import { getHotkeyPlatform } from "../../hotkeys/platform";
import { remoteConnectionForWorkspace } from "./remoteRouting";

let key: Promise<string> | null = null;

/**
 * Where the frame of a project's web page finds it (`page_protocol.rs`).
 * Another `version` loads it again.
 */
export async function filePageUrl(
  workspaceId: string,
  path: string,
  version: number,
): Promise<string> {
  key ??= invoke<string>("page_key");
  key.catch(() => {
    key = null;
  });
  const machine = remoteConnectionForWorkspace(workspaceId) ?? "-";
  const parts = [await key, machine, workspaceId, ...path.split("/")].map(encodeURIComponent);
  const origin =
    getHotkeyPlatform() === "windows"
      ? "http://owlroom-page.localhost"
      : "owlroom-page://localhost";
  return `${origin}/${parts.join("/")}?v=${version}`;
}
