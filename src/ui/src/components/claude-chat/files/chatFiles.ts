/** What one message to Claude can carry. */
export const MAX_FILES = 10;
export const MAX_BYTES = 45 * 1024 * 1024;

const PICTURES = new Set(["image/png", "image/jpeg", "image/gif", "image/webp", "image/svg+xml", "image/bmp"]);

export const isPicture = (mediaType: string | null) => PICTURES.has(mediaType ?? "");

/** As many of `coming` as still fit, in order, and the rest. */
export function admit<T extends { size_bytes: number }>(
  have: readonly { size_bytes: number }[],
  coming: readonly T[],
): { taken: T[]; refused: T[] } {
  const taken: T[] = [];
  const refused: T[] = [];
  let count = have.length;
  let bytes = have.reduce((sum, { size_bytes }) => sum + size_bytes, 0);
  for (const file of coming) {
    if (count >= MAX_FILES || bytes + file.size_bytes > MAX_BYTES) {
      refused.push(file);
      continue;
    }
    count += 1;
    bytes += file.size_bytes;
    taken.push(file);
  }
  return { taken, refused };
}

const lastPart = (path: string) => path.trim().split(/[\\/]/).at(-1) ?? "";

/**
 * The files of a paste, or none when its text is what is meant: a copied cell
 * comes with a picture of itself. Copied files come with their names or paths
 * as text on some systems.
 */
export function pastedFiles(data: Pick<DataTransfer, "files" | "getData"> | null): File[] {
  const files = Array.from(data?.files ?? []);
  if (files.length === 0) return files;
  const text = data?.getData("text/plain").trim() ?? "";
  if (!text) return files;
  const names = new Set(files.map((f) => f.name));
  const onlyNames = text.split(/\r\n|\r|\n/).every((line) => {
    const name = lastPart(line);
    try {
      return names.has(name) || names.has(decodeURIComponent(name));
    } catch {
      return false;
    }
  });
  return onlyNames ? files : [];
}

/** So that a long name keeps its end, where the extension is. */
export function cutName(name: string): [start: string, end: string] {
  const chars = [...name];
  const at = Math.max(0, chars.length - 9);
  return [chars.slice(0, at).join(""), chars.slice(at).join("")];
}

export function toBase64(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",", 2)[1] ?? "");
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}
