import { startTransition, useEffect, useRef, useState } from "react";
import { loadCommitFileDiff, loadFileDiff } from "../../services/tauri";
import type { FileDiff } from "../../types/diff";
import { changeKey, type Change } from "./changesModel";

/** Where the changes are read, and what they are compared with. */
export interface DiffPlace {
  workspaceId: string;
  folder: string;
  mergeBase: string | null;
}

interface Loaded {
  diff: FileDiff | null;
  error: string | null;
}

/** Each one starts git, here or on the computer that shares the files. */
const AT_ONCE = 3;
let running = 0;
const waiting: (() => void)[] = [];

async function inTurn<T>(job: () => Promise<T>): Promise<T> {
  if (running >= AT_ONCE) await new Promise<void>((go) => waiting.push(go));
  else running++;
  try {
    return await job();
  } finally {
    const next = waiting.shift();
    if (next) next();
    else running--;
  }
}

/** What was shown lately, so that coming back shows it at once. */
const KEPT = 60;
const KEPT_LINES = 60_000;
const kept = new Map<string, Loaded>();

const linesIn = ({ diff }: Loaded) =>
  diff?.hunks.reduce((sum, hunk) => sum + hunk.lines.length, 0) ?? 0;

function keep(key: string, loaded: Loaded): void {
  kept.delete(key);
  kept.set(key, loaded);
  let lines = 0;
  for (const one of kept.values()) lines += linesIn(one);
  for (const [oldest, one] of kept) {
    if (oldest === key || (kept.size <= KEPT && lines <= KEPT_LINES)) return;
    lines -= linesIn(one);
    kept.delete(oldest);
  }
}

const load = ({ file, layer, commit }: Change, { workspaceId, folder, mergeBase }: DiffPlace) =>
  commit
    ? loadCommitFileDiff(folder, commit, file.path, workspaceId)
    : loadFileDiff(folder, mergeBase ?? "", file.path, layer ?? undefined, workspaceId);

const sameLines = (a: FileDiff, b: FileDiff) =>
  a === b || JSON.stringify(a.hunks) === JSON.stringify(b.hunks);

/**
 * The changed lines of a file, once somebody could see them. `seen` is the
 * list they belong to: a new one means that git looked again, so this does,
 * too. The old lines stay until the new ones are there, and when nothing is
 * different.
 */
export function useFileDiff(
  change: Change,
  place: DiffPlace,
  wanted: boolean,
  seen: unknown,
): Loaded | null {
  const key = [place.workspaceId, place.mergeBase, changeKey(change)].join("\n");
  const [shown, setShown] = useState<{ key: string; loaded: Loaded } | null>(null);
  const read = useRef<{ key: string; seen: unknown } | null>(null);
  const isKnown = place.mergeBase !== null || change.commit !== null;
  const { folder, workspaceId, mergeBase } = place;
  const { file, layer, commit } = change;
  const { path, status } = file;

  useEffect(() => {
    if (!wanted || !isKnown) return;
    if (read.current?.key === key && read.current.seen === seen) return;
    let over = false;
    const put = (loaded: Loaded) => {
      if (over) return;
      read.current = { key, seen };
      const before = kept.get(key);
      const same = before?.diff && loaded.diff && sameLines(before.diff, loaded.diff);
      const next = same ? before : loaded;
      keep(key, next);
      // Many lines are put on the screen between frames, not in one go.
      startTransition(() =>
        setShown((now) => (now?.key === key && now.loaded === next ? now : { key, loaded: next })),
      );
    };
    void inTurn(async () => {
      if (over) return;
      try {
        const wantedChange = { file: { path, status }, layer, commit };
        put({ diff: await load(wantedChange, { folder, workspaceId, mergeBase }), error: null });
      } catch (error) {
        put({ diff: null, error: String(error) });
      }
    });
    return () => {
      over = true;
    };
  }, [wanted, isKnown, key, seen, path, status, layer, commit, folder, workspaceId, mergeBase]);

  return shown?.key === key ? shown.loaded : (kept.get(key) ?? null);
}
