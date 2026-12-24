import { useCallback, useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { readAnyFileAsBase64 } from "../../../services/tauri";
import { useAppStore } from "../../../stores/useAppStore";
import type { StoredAttachment } from "../../../types/chat";
import { admit, MAX_BYTES, toBase64 } from "./chatFiles";

const NONE: StoredAttachment[] = [];

/** The names of files that did not come along, by why. */
export interface NotAdded {
  tooMuch: string[];
  unreadable: string[];
}

const nameOf = (path: string) => path.split(/[\\/]/).at(-1) || path;

export interface ClaudeFiles {
  list: StoredAttachment[];
  notAdded: NotAdded | null;
  addFiles: (files: File[]) => void;
  addPaths: (paths: string[]) => void;
  /** Ask for files. */
  pick: () => void;
  remove: (id: string) => void;
  /** They go with a message now. */
  take: () => StoredAttachment[];
  /** The message didn't go. */
  giveBack: (files: StoredAttachment[]) => void;
}

/** The files for the next message to a session, kept with its draft. */
export function useClaudeFiles(sessionId: string, onScreen: boolean): ClaudeFiles {
  const list = useAppStore((s) => s.pendingAttachmentsBySession[sessionId]) ?? NONE;
  const [notAdded, setNotAdded] = useState<NotAdded | null>(null);

  const change = useCallback(
    (next: (now: StoredAttachment[]) => StoredAttachment[]) => {
      const store = useAppStore.getState();
      const now = store.pendingAttachmentsBySession[sessionId] ?? NONE;
      store.setPendingAttachmentsForSession(sessionId, next(now));
    },
    [sessionId],
  );

  const add = useCallback(
    async (coming: { name: string; read: () => Promise<Omit<StoredAttachment, "id"> | null> }[]) => {
      const tooMuch: string[] = [];
      const unreadable: string[] = [];
      setNotAdded(null);
      // One after the other: ten large files at once would all be in memory
      // before the first is refused.
      for (const { name, read } of coming) {
        try {
          const file = await read();
          if (!file) {
            tooMuch.push(name);
            continue;
          }
          change((now) => {
            const { taken } = admit(now, [{ ...file, id: crypto.randomUUID() }]);
            if (taken.length === 0) tooMuch.push(name);
            return [...now, ...taken];
          });
        } catch (error) {
          console.error("Failed to read a file:", error);
          (/too large/i.test(String(error)) ? tooMuch : unreadable).push(name);
        }
      }
      if (tooMuch.length + unreadable.length > 0) setNotAdded({ tooMuch, unreadable });
    },
    [change],
  );

  const addFiles = useCallback(
    (files: File[]) =>
      void add(
        files.map((file) => ({
          name: file.name,
          read: async () =>
            file.size > MAX_BYTES
              ? null
              : {
                  filename: file.name || "file",
                  media_type: file.type || "application/octet-stream",
                  data_base64: await toBase64(file),
                  size_bytes: file.size,
                  text_content: null,
                },
        })),
      ),
    [add],
  );

  const addPaths = useCallback(
    (paths: string[]) =>
      void add(
        paths.map((path) => ({
          name: nameOf(path),
          read: async () => {
            const { filename, media_type, data_base64, size_bytes } = await readAnyFileAsBase64(path);
            return { filename, media_type, data_base64, size_bytes, text_content: null };
          },
        })),
      ),
    [add],
  );

  const pick = useCallback(() => {
    open({ multiple: true })
      .then((picked) => picked && addPaths([picked].flat()))
      .catch((error) => console.error("Failed to open the file dialog:", error));
  }, [addPaths]);

  // Files other parts of the app put into the message box.
  const prefill = useAppStore((s) => s.pendingAttachmentsPrefill);
  useEffect(() => {
    if (!onScreen || !prefill?.length) return;
    useAppStore.getState().setPendingAttachmentsPrefill(null);
    void add(
      prefill.map(({ filename, media_type, data_base64 }) => ({
        name: filename,
        read: async () => ({
          filename,
          media_type,
          data_base64,
          size_bytes: Math.floor((data_base64.length * 3) / 4),
          text_content: null,
        }),
      })),
    );
  }, [prefill, onScreen, add]);

  return useMemo(
    () => ({
      list,
      notAdded,
      addFiles,
      addPaths,
      pick,
      remove: (id) => {
        setNotAdded(null);
        change((now) => now.filter((file) => file.id !== id));
      },
      take: () => {
        setNotAdded(null);
        change(() => NONE);
        return list;
      },
      giveBack: (files) => change((now) => [...files, ...now]),
    }),
    [list, notAdded, addFiles, addPaths, pick, change],
  );
}
