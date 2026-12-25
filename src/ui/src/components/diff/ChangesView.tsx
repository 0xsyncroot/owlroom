import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { bootstrapGrammarRegistry } from "../../utils/grammarRegistry";
import { MINUS } from "../../utils/format";
import {
  changesBaseLabel,
  changesChurn,
  splitChangePath,
} from "../right-sidebar/changesSummaryModel";
import { ContextMenu, type ContextMenuItem } from "../shared/ContextMenu";
import { IconButton } from "../shared/IconButton";
import { SegmentedControl } from "../shared/SegmentedControl";
import { Icon } from "../ui";
import {
  changeKey,
  changesIn,
  rangeOf,
  type Change,
  type ChangeLists,
  type ChangeRange,
} from "./changesModel";
import { FileChanges } from "./FileChanges";
import type { DiffPlace } from "./useFileDiff";
import styles from "./ChangesView.module.css";

/** Files this far below or above what is seen are loaded, too. */
const NEAR = "600px";
const RANGES: Exclude<ChangeRange, "commit">[] = ["all", "uncommitted", "committed"];

/** All changed files below each other, at the one that was asked for. */
export function ChangesView({ workspaceId }: { workspaceId: string }) {
  const { t } = useTranslation("chat");
  const path = useAppStore((s) => s.diffSelectedFile);
  const layer = useAppStore((s) => s.diffSelectedLayer);
  const commit = useAppStore((s) => s.diffSelectedCommitHash);
  const files = useAppStore((s) => s.diffFiles);
  const staged = useAppStore((s) => s.diffStagedFiles);
  const commits = useAppStore((s) => s.commitHistory);
  const mergeBase = useLastKnown(useAppStore((s) => s.diffMergeBase), workspaceId);
  const isLoading = useAppStore((s) => s.diffLoading);
  const mode = useAppStore((s) => s.diffViewMode);
  const setMode = useAppStore((s) => s.setDiffViewMode);
  const openDiffTab = useAppStore((s) => s.openDiffTab);
  const setCommit = useAppStore((s) => s.setDiffSelectedCommitHash);
  const openFileTab = useAppStore((s) => s.openFileTab);
  const folder = useAppStore(
    (s) => s.workspaces.find((w) => w.id === workspaceId)?.worktree_path ?? null,
  );
  const base = useAppStore((s) => {
    const repo = s.workspaces.find((w) => w.id === workspaceId)?.repository_id;
    return changesBaseLabel(repo ? s.defaultBranches[repo] : null);
  });
  const grammarsReady = useGrammars();
  const [menu, setMenu] = useState<{ of: "range" | "files"; x: number; y: number } | null>(null);

  const range = rangeOf(layer, commit);
  const lists = useMemo<ChangeLists>(() => ({ files, staged, commits }), [files, staged, commits]);
  const now = useMemo(() => changesIn(range, lists, commit), [range, lists, commit]);
  const changes = useSteady(now, isLoading, `${workspaceId}\n${range}\n${commit ?? ""}`);
  const asked = path === null ? null : changeKey({ file: { path, status: "Modified" }, layer, commit });

  const place = useMemo<DiffPlace | null>(
    () => (folder ? { workspaceId, folder, mergeBase } : null),
    [workspaceId, folder, mergeBase],
  );
  const openFile = useCallback((file: string) => openFileTab(workspaceId, file), [openFileTab, workspaceId]);
  const { listRef, near } = useNear(changes);
  useAskedInSight(listRef, asked, useAppStore((s) => s.diffAsked), changes);

  const show = (change: Change | undefined) => {
    if (!change) return;
    openDiffTab(workspaceId, change.file.path, change.layer);
    setCommit(change.commit);
  };
  const labelOf = (which: ChangeRange) =>
    which === "commit"
      ? t("changes_commit", {
          hash: commits?.find(({ hash }) => hash === commit)?.short_hash ?? commit?.slice(0, 7),
        })
      : which === "all"
        ? base
          ? t("changes_since", { base })
          : t("changes_all")
        : t(which === "committed" ? "rail_changes_committed" : "rail_changes_uncommitted");

  const rangeItems: ContextMenuItem[] = RANGES.map((which) => {
    const own = changesIn(which, lists, null);
    return {
      label: labelOf(which),
      shortcut: String(own.length),
      checked: which === range,
      disabled: own.length === 0,
      onSelect: () => show(own[0]),
    };
  });
  const fileItems: ContextMenuItem[] = changes.map((change) => {
    const { name, dir } = splitChangePath(change.file.path);
    return { label: name, description: dir || undefined, onSelect: () => show(change) };
  });
  const openMenu = (of: "range" | "files") => (e: React.MouseEvent<HTMLElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    setMenu(menu?.of === of ? null : { of, x: box.left, y: box.bottom + 4 });
  };
  const { added, removed } = changesChurn(changes.map(({ file }) => file));

  return (
    <div className={styles.view}>
      <div className={styles.bar}>
        <button
          type="button"
          className={styles.range}
          aria-haspopup="menu"
          aria-expanded={menu?.of === "range"}
          onClick={openMenu("range")}
        >
          <span>{labelOf(range)}</span>
          <Icon name="chevron-down" size={14} />
        </button>
        {added + removed > 0 && (
          <span className={styles.total}>
            <span className={styles.added}>+{added}</span>{" "}
            <span className={styles.removed}>{MINUS}{removed}</span>
          </span>
        )}
        <div className={styles.actions}>
          <SegmentedControl
            ariaLabel={t("diff_view_mode_aria")}
            value={mode}
            onChange={setMode}
            options={[
              {
                value: "Unified",
                icon: <Icon name="lines" size={14} aria-hidden="true" />,
                tooltip: t("diff_tooltip_unified_view"),
              },
              {
                value: "SideBySide",
                icon: <Icon name="split-view" size={14} aria-hidden="true" />,
                tooltip: t("diff_tooltip_split_view"),
              },
            ]}
          />
          <IconButton
            tooltip={t("changes_go_to_file")}
            aria-haspopup="menu"
            disabled={changes.length < 2}
            onClick={openMenu("files")}
          >
            <Icon name="search" size={14} aria-hidden="true" />
          </IconButton>
        </div>
      </div>
      <div className={styles.list} ref={listRef} tabIndex={-1}>
        {!place || changes.length === 0 ? (
          <div className={styles.empty}>{t(isLoading ? "diff_loading" : "diff_no_changes")}</div>
        ) : (
          changes.map((change) => {
            const key = changeKey(change);
            return (
              <section key={key} className={styles.file} data-change-key={key}>
                <FileChanges
                  change={change}
                  place={place}
                  mode={mode}
                  near={near.has(key)}
                  asked={key === asked}
                  seen={near.has(key) ? files : null}
                  grammarsReady={grammarsReady}
                  onOpenFile={openFile}
                />
              </section>
            );
          })
        )}
      </div>
      {menu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          label={t(menu.of === "range" ? "changes_range" : "changes_go_to_file")}
          items={menu.of === "range" ? rangeItems : fileItems}
          onClose={() => setMenu(null)}
        />
      )}
    </div>
  );
}

/** What it was before, while it isn't known. */
function useLastKnown(value: string | null, of: string): string | null {
  const [last, setLast] = useState({ of, value });
  if (last.of !== of || (value !== null && value !== last.value)) setLast({ of, value });
  return value ?? (last.of === of ? last.value : null);
}

/** While git looks again the list is empty for a moment: the one before stays.
 *  A file that is as it was keeps its object, so that it isn't drawn again. */
function useSteady(changes: Change[], isLoading: boolean, of: string): Change[] {
  const [last, setLast] = useState({ of, changes });
  let next = last;
  if (last.of !== of) {
    next = { of, changes };
  } else if (last.changes !== changes && (changes.length > 0 || !isLoading)) {
    const before = new Map(last.changes.map((change) => [changeKey(change), change]));
    const steady = changes.map((change) => {
      const old = before.get(changeKey(change));
      return old && JSON.stringify(old) === JSON.stringify(change) ? old : change;
    });
    const isSame =
      steady.length === last.changes.length && steady.every((change, i) => change === last.changes[i]);
    if (!isSame) next = { of, changes: steady };
  }
  if (next !== last) setLast(next);
  return next.changes;
}

function useGrammars(): boolean {
  const [ready, setReady] = useState(false);
  useEffect(() => {
    let over = false;
    void bootstrapGrammarRegistry().then(() => {
      if (!over) setReady(true);
    });
    return () => {
      over = true;
    };
  }, []);
  return ready;
}

/** Which files are in sight, or will be soon. */
function useNear(changes: Change[]) {
  const listRef = useRef<HTMLDivElement>(null);
  const [near, setNear] = useState<ReadonlySet<string>>(new Set());
  useEffect(() => {
    const list = listRef.current;
    if (!list || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver(
      (entries) =>
        setNear((now) => {
          const next = new Set(now);
          for (const { target, isIntersecting } of entries) {
            const key = (target as HTMLElement).dataset.changeKey ?? "";
            if (isIntersecting) next.add(key);
            else next.delete(key);
          }
          return next;
        }),
      { root: list, rootMargin: `${NEAR} 0px` },
    );
    for (const file of list.children) observer.observe(file);
    return () => observer.disconnect();
  }, [changes]);
  return { listRef, near };
}

/** Brings the file that was asked for to the top, and keeps it there while
 *  the ones above it get their lines, until the person scrolls. */
function useAskedInSight(
  listRef: React.RefObject<HTMLDivElement | null>,
  asked: string | null,
  times: number,
  changes: Change[],
) {
  const isThere = asked !== null && changes.some((change) => changeKey(change) === asked);
  useLayoutEffect(() => {
    const list = listRef.current;
    const file =
      list && [...list.children].find((el) => (el as HTMLElement).dataset.changeKey === asked);
    if (!isThere || !list || !(file instanceof HTMLElement)) return;
    const align = () => {
      list.scrollTop = file.offsetTop - list.offsetTop;
    };
    align();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(align);
    for (const other of list.children) observer.observe(other);
    const stop = () => observer.disconnect();
    const moves = ["wheel", "pointerdown", "keydown", "touchmove"] as const;
    moves.forEach((move) => list.addEventListener(move, stop, { passive: true }));
    const timer = setTimeout(stop, 3000);
    return () => {
      clearTimeout(timer);
      moves.forEach((move) => list.removeEventListener(move, stop));
      stop();
    };
  }, [listRef, asked, times, isThere]);
}
