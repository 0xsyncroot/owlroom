import { invoke } from "@tauri-apps/api/core";
import type { FileStatus, GitFileLayer } from "../../types/diff";
import { listRemoteFiles } from "./remoteFiles";
import { remoteConnectionForWorkspace } from "./remoteRouting";

export interface FileEntry {
  path: string;
  is_directory: boolean;
  git_status?: FileStatus | null;
  git_layer?: GitFileLayer | null;
}

export function listWorkspaceFiles(
  workspaceId: string,
): Promise<FileEntry[]> {
  const connectionId = remoteConnectionForWorkspace(workspaceId);
  if (connectionId) return listRemoteFiles(connectionId, workspaceId);
  return invoke("list_workspace_files", { workspaceId });
}

/** The same without what git knows of them, and without starting git. */
export function listFileNames(workspaceId: string): Promise<FileEntry[]> {
  const connectionId = remoteConnectionForWorkspace(workspaceId);
  if (connectionId) return listRemoteFiles(connectionId, workspaceId);
  return invoke("list_workspace_files", { workspaceId, namesOnly: true });
}
