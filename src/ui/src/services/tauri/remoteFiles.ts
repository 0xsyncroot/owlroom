// The app has set it up by then. Its own module brings React with it.
import i18n from "i18next";
import type { FileEntry } from "./fileMentions";
import type { FileBytesContent, FileContent } from "./files";
import { sendRemoteCommand } from "./remote";

/**
 * The files of a workspace on a paired machine, to look at. What was read is
 * asked for with its mark, and comes again only when it changed: the panels
 * ask every few seconds.
 */

interface Kept<T> {
  mark: string;
  value: T;
}

const MAX_FILES = 12;
const listings = new Map<string, Kept<FileEntry[]>>();
const files = new Map<string, Kept<FileContent>>();

/** The same array as before while nothing changed. */
export async function listRemoteFiles(
  connectionId: string,
  workspaceId: string,
): Promise<FileEntry[]> {
  const known = listings.get(workspaceId);
  const answer = await ask<{ mark: string; files?: string[] }>(
    connectionId,
    "list_workspace_files",
    { workspace_id: workspaceId, known: known?.mark },
  );
  if (!answer.files) return known?.value ?? [];
  const value = answer.files.map((path) => ({ path, is_directory: path.endsWith("/") }));
  listings.set(workspaceId, { mark: answer.mark, value });
  return value;
}

/** The same object as before while nothing changed. */
export async function readRemoteFile(
  connectionId: string,
  workspaceId: string,
  path: string,
): Promise<FileContent> {
  const key = `${workspaceId}:${path}`;
  const known = files.get(key);
  const answer = await ask<{ mark: string; file?: FileContent }>(
    connectionId,
    "read_workspace_file",
    { workspace_id: workspaceId, relative_path: path, known: known?.mark },
  );
  const value = answer.file ?? known?.value;
  if (!value) throw new Error(i18n.t("modals:files_gone"));
  files.delete(key);
  files.set(key, { mark: answer.mark, value });
  for (const oldest of files.keys()) {
    if (files.size <= MAX_FILES) break;
    files.delete(oldest);
  }
  return value;
}

export async function readRemoteFileBytes(
  connectionId: string,
  workspaceId: string,
  path: string,
): Promise<FileBytesContent> {
  const params = { workspace_id: workspaceId, relative_path: path };
  const answer = await ask<{ file: FileBytesContent }>(
    connectionId,
    "read_workspace_file_bytes",
    params,
  );
  return answer.file;
}

async function ask<T>(
  connectionId: string,
  method: string,
  params: Record<string, unknown>,
): Promise<T> {
  try {
    return (await sendRemoteCommand(connectionId, method, params)) as T;
  } catch (error) {
    throw new Error(readable(String(error)), { cause: error });
  }
}

function readable(error: string): string {
  if (error.includes("WORKSPACE_FILE_NOT_FOUND")) return i18n.t("modals:files_gone");
  // That machine has an older Owlroom.
  if (error.includes("Unknown method")) return i18n.t("modals:files_old_host");
  return error;
}
