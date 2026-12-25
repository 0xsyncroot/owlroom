// The app has set it up by then. Its own module brings React with it.
import i18n from "i18next";
import type { FileEntry } from "./fileMentions";
import type { FileBytesContent, FileContent } from "./files";
import { sendRemoteCommand } from "./remote";

/**
 * The files of a workspace on a paired machine, to look at. What was read is
 * asked for with its mark, and comes again only when it changed: the panels
 * ask every few seconds.
 *
 * Nothing of it is written to this machine's drive. The memory it takes has a
 * limit too, since people look at many files a day.
 */

interface Kept<T> {
  mark: string;
  value: T;
}

/** The ones that were used last, up to `max` letters together. The newest one
 *  stays in any case. */
class Memory<T> {
  private kept = new Map<string, Kept<T> & { size: number }>();
  private readonly max: number;

  constructor(max: number) {
    this.max = max;
  }

  get(key: string): Kept<T> | undefined {
    return this.kept.get(key);
  }

  set(key: string, one: Kept<T>, size: number): void {
    this.kept.delete(key);
    this.kept.set(key, { ...one, size });
    let all = [...this.kept.values()].reduce((sum, { size }) => sum + size, 0);
    for (const [oldest, { size }] of this.kept) {
      if (all <= this.max || oldest === key) break;
      this.kept.delete(oldest);
      all -= size;
    }
  }
}

const listings = new Memory<FileEntry[]>(4_000_000);
const files = new Memory<FileContent>(4_000_000);

const sizeOf = (entries: FileEntry[]) =>
  entries.reduce((sum, { path }) => sum + path.length, 0);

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
  if (!answer.files) {
    if (!known) return [];
    listings.set(workspaceId, known, sizeOf(known.value));
    return known.value;
  }
  const value = answer.files.map((path) => ({ path, is_directory: path.endsWith("/") }));
  listings.set(workspaceId, { mark: answer.mark, value }, sizeOf(value));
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
  files.set(key, { mark: answer.mark, value }, value.content?.length ?? 0);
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
