import { loadClaudeChatFile } from "../../../services/tauri/claudeChat";
import { base64ToBytes } from "../../../utils/base64";

/** Pictures of conversations that were on screen, up to so many bytes. The
 *  oldest go first. */
const KEPT_BYTES = 50 * 1024 * 1024;
const pictures = new Map<string, Promise<Blob>>();
const sizes = new Map<string, number>();

function forget(key: string): void {
  pictures.delete(key);
  sizes.delete(key);
}

const keyOf = (sessionId: string, entryId: string, index: number) =>
  `${sessionId}\n${entryId}\n${index}`;

function keep(key: string, picture: Promise<Blob>): Promise<Blob> {
  pictures.delete(key);
  pictures.set(key, picture);
  void picture.then(
    ({ size }) => {
      if (pictures.get(key) !== picture) return;
      sizes.set(key, size);
      let all = [...sizes.values()].reduce((sum, bytes) => sum + bytes, 0);
      for (const [oldest] of pictures) {
        if (all <= KEPT_BYTES || oldest === key) return;
        all -= sizes.get(oldest) ?? 0;
        forget(oldest);
      }
    },
    () => {},
  );
  return picture;
}

/** A picture of a message, from Claude's own record of it. */
export function pictureOf(sessionId: string, entryId: string, index: number): Promise<Blob> {
  const key = keyOf(sessionId, entryId, index);
  const known = pictures.get(key);
  if (known) return keep(key, known);
  const picture = loadClaudeChatFile(sessionId, entryId, index).then(
    ({ media_type, data_base64 }) => new Blob([base64ToBytes(data_base64)], { type: media_type }),
  );
  picture.catch(() => {
    // The next look tries again.
    if (pictures.get(key) === picture) forget(key);
  });
  return keep(key, picture);
}

/** What this window has sent itself needs no way back. */
export function knowPicture(sessionId: string, entryId: string, index: number, picture: Blob): void {
  keep(keyOf(sessionId, entryId, index), Promise.resolve(picture));
}
