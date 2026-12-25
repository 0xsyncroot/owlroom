import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { readWorkspaceFileForViewer } from "../../services/tauri";
import type { FileContent } from "../../services/tauri";
import type { DiffViewMode } from "../../types";
import { getFileIconName } from "../../utils/fileIcons";
import { formatBytes } from "../../utils/formatBytes";
import { MINUS } from "../../utils/format";
import { languageForFile } from "../../utils/languageForFile";
import { ChooseAvailableContext } from "../chat/richBlocks/ChooseAvailableContext";
import { MessageMarkdown } from "../chat/MessageMarkdown";
import { splitChangePath } from "../right-sidebar/changesSummaryModel";
import { CopyButton } from "../shared/CopyButton";
import { IconButton } from "../shared/IconButton";
import { Button, Icon } from "../ui";
import { ChangedLines } from "./ChangedLines";
import {
  changeKey,
  endsOnDisk,
  gapAfter,
  gapsBefore,
  isNew,
  placeOf,
  unchanged,
  type Change,
  type Gap,
} from "./changesModel";
import { oldSideTextFromDiff } from "./diffCopy";
import { useFileDiff, type DiffPlace } from "./useFileDiff";
import styles from "./ChangesView.module.css";

const MARKDOWN = /\.(md|markdown)$/i;
/** More changed lines than this are shown when somebody asks for them. */
const MANY_LINES = 1500;
/** How many unchanged lines come with one press. */
const MORE_LINES = 200;
const LINE_HEIGHT = 20;

interface FileChangesProps {
  change: Change;
  place: DiffPlace;
  mode: DiffViewMode;
  /** Close enough to be looked at soon. */
  near: boolean;
  /** Somebody asked for this one. */
  asked: boolean;
  /** The list it is in, see `useFileDiff`. */
  seen: unknown;
  grammarsReady: boolean;
  onOpenFile: (path: string) => void;
}

/** One changed file: its name, and the lines that changed. */
export const FileChanges = memo(function FileChanges({
  change,
  place,
  mode,
  near,
  asked,
  seen,
  grammarsReady,
  onOpenFile,
}: FileChangesProps) {
  const { t } = useTranslation("chat");
  const { t: tCommon } = useTranslation("common");
  const { file, layer, commit } = change;
  const { path, status } = file;
  const { name, dir } = splitChangePath(path);
  const changedLines = (file.additions ?? 0) + (file.deletions ?? 0);
  const isMuch = changedLines > MANY_LINES;
  const isDeleted = status === "Deleted";
  const [folded, setFolded] = useState<boolean | null>(null);
  const [allWanted, setAllWanted] = useState(false);
  const [rendered, setRendered] = useState(false);
  const isOpen = folded === null ? asked || !isDeleted : !folded;
  const shows = isOpen && (!isMuch || allWanted);
  const loaded = useFileDiff(change, place, near && shows && !rendered, seen);
  const diff = loaded?.diff ?? null;
  const language = useMemo(
    () => languageForFile(path),
    // A plugin's languages are known a little later.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [path, grammarsReady],
  );
  const canOpen = !isDeleted;

  const copySource = useCallback(async () => {
    if (isDeleted) return oldSideTextFromDiff(diff);
    const { content, is_binary, truncated } = await readWorkspaceFileForViewer(place.workspaceId, path);
    return is_binary || truncated ? null : content;
  }, [isDeleted, diff, place.workspaceId, path]);

  const word =
    typeof status === "object"
      ? t("changes_renamed", { from: status.Renamed.from })
      : isDeleted
        ? t("changes_deleted")
        : isNew(change)
          ? t("changes_new")
          : null;

  return (
    <>
      <header className={styles.head}>
        <button
          type="button"
          className={styles.fold}
          aria-expanded={isOpen}
          title={path}
          onClick={() => setFolded(isOpen)}
        >
          <Icon name={isOpen ? "chevron-down" : "chevron-right"} size={14} />
          <Icon name={getFileIconName(path)} size={14} />
          <span className={styles.name}>{name}</span>
          {dir && <span className={styles.dir}>{dir}</span>}
          {layer === "staged" && <span className={styles.word}>{tCommon("rs_group_staged")}</span>}
          {word && <span className={styles.word}>{word}</span>}
        </button>
        {!!file.additions && <span className={styles.added}>+{file.additions}</span>}
        {!!file.deletions && <span className={styles.removed}>{MINUS}{file.deletions}</span>}
        {MARKDOWN.test(path) && canOpen && !commit && (
          <IconButton
            onClick={() => {
              setRendered(!rendered);
              setFolded(false);
            }}
            tooltip={t(rendered ? "diff_tooltip_diff_view" : "diff_tooltip_preview")}
          >
            <Icon name={rendered ? "compare" : "show"} size={14} aria-hidden="true" />
          </IconButton>
        )}
        <CopyButton
          source={copySource}
          tooltip={{
            copy: t("diff_tooltip_copy_contents"),
            copied: t("diff_tooltip_copied"),
            failed: t("diff_tooltip_copy_failed"),
          }}
        />
        {canOpen && (
          <IconButton onClick={() => onOpenFile(path)} tooltip={t("changes_open_file")}>
            <Icon name="arrow-up-right" size={14} aria-hidden="true" />
          </IconButton>
        )}
      </header>
      {!isOpen ? null : rendered ? (
        <Rendered workspaceId={place.workspaceId} path={path} />
      ) : isMuch && !allWanted ? (
        <div className={styles.note}>
          <Button size="sm" variant="ghost" onClick={() => setAllWanted(true)}>
            {t("changes_show_many", { count: changedLines })}
          </Button>
        </div>
      ) : loaded?.error ? (
        <div className={styles.note}>{t("diff_preview_failed", { error: loaded.error })}</div>
      ) : !diff ? (
        <div
          className={styles.waits}
          style={{ height: Math.min(Math.max(changedLines, 1) + 6, 200) * LINE_HEIGHT }}
        />
      ) : diff.is_binary ? (
        <div className={styles.note}>{t("diff_binary_changed")}</div>
      ) : diff.hunks.length === 0 ? (
        <div className={styles.note}>{t("diff_no_changes")}</div>
      ) : (
        <Hunks
          key={changeKey(change)}
          change={change}
          diff={diff}
          workspaceId={place.workspaceId}
          language={language}
          mode={mode}
        />
      )}
    </>
  );
});

function Hunks({
  change,
  diff,
  workspaceId,
  language,
  mode,
}: {
  change: Change;
  diff: NonNullable<ReturnType<typeof useFileDiff>>["diff"] & object;
  workspaceId: string;
  language: string | null;
  mode: DiffViewMode;
}) {
  const { t } = useTranslation("chat");
  const { hunks } = diff;
  const plain = isNew(change);
  const gaps = useMemo(() => gapsBefore(hunks), [hunks]);
  const canRead = endsOnDisk(change) && !plain;
  // Of each gap, how many lines next to the change below it are shown. The
  // last one is what follows the file's last change.
  const [opened, setOpened] = useState<Record<number, number>>({});
  const [text, setText] = useState<{ of: typeof diff; lines: string[] } | null>(null);
  const wanted = Object.keys(opened).length > 0;
  const { path } = change.file;

  // Read again with each new set of changes: the lines have moved.
  useEffect(() => {
    if (!wanted) return;
    let over = false;
    readWorkspaceFileForViewer(workspaceId, path).then(
      ({ content }) => {
        if (over || content === null) return;
        const lines = content.split(/\r?\n/);
        if (lines.at(-1) === "") lines.pop();
        setText({ of: diff, lines });
      },
      () => {},
    );
    return () => {
      over = true;
    };
  }, [wanted, workspaceId, path, diff]);

  const known = text?.of === diff ? text.lines : null;
  const more = (gap: number) => setOpened((now) => ({ ...now, [gap]: (now[gap] ?? 0) + MORE_LINES }));
  const linesOf = ({ toOld }: Gap, from: number, to: number) =>
    known?.slice(from - 1, to).map((content, i) => unchanged(content, from + i, toOld)) ?? [];

  const after = known && !plain ? gapAfter(hunks, known.length) : null;
  const tail = after ? Math.min(opened[hunks.length] ?? 0, after.count) : 0;

  return (
    <div className={styles.lines}>
      {hunks.map((hunk, i) => {
        const gap = gaps[i];
        const shown = known ? Math.min(opened[i] ?? 0, gap.count) : 0;
        const end = gap.from + gap.count;
        return (
          <div key={i}>
            {gap.count - shown > 0 && (
              <GapRow
                label={t("changes_unmodified", { count: gap.count - shown })}
                place={placeOf(hunk.header)}
                icon={i === 0 ? "chevron-up" : "unfold"}
                onOpen={canRead ? () => more(i) : undefined}
              />
            )}
            {shown > 0 && (
              <ChangedLines lines={linesOf(gap, end - shown, end - 1)} language={language} mode={mode} />
            )}
            <ChangedLines lines={hunk.lines} language={language} mode={mode} plain={plain} />
          </div>
        );
      })}
      {after && tail > 0 && (
        <ChangedLines lines={linesOf(after, after.from, after.from + tail - 1)} language={language} mode={mode} />
      )}
      {canRead && (!after || after.count > tail) && (
        <GapRow label={t("changes_more_lines")} icon="chevron-down" onOpen={() => more(hunks.length)} />
      )}
    </div>
  );
}

function GapRow({
  label,
  place,
  icon,
  onOpen,
}: {
  label: string;
  place?: string;
  icon: "chevron-up" | "chevron-down" | "unfold";
  onOpen?: () => void;
}) {
  return (
    <button type="button" className={styles.gap} disabled={!onOpen} onClick={onOpen}>
      <Icon name={icon} size={14} />
      <span>{label}</span>
      {place && <code className={styles.place}>{place}</code>}
    </button>
  );
}

/** A Markdown file as it looks, with the changes. */
function Rendered({ workspaceId, path }: { workspaceId: string; path: string }) {
  const { t } = useTranslation("chat");
  const [file, setFile] = useState<FileContent | string | null>(null);
  const latest = useRef(0);
  useEffect(() => {
    const own = ++latest.current;
    const put = (next: FileContent | string) => {
      if (own === latest.current) setFile(next);
    };
    readWorkspaceFileForViewer(workspaceId, path).then(put, (error) => put(String(error)));
  }, [workspaceId, path]);

  if (file === null) return <div className={styles.waits} style={{ height: 10 * LINE_HEIGHT }} />;
  if (typeof file === "string") {
    return <div className={styles.note}>{t("diff_preview_failed", { error: file })}</div>;
  }
  if (file.is_binary || file.content === null) {
    return <div className={styles.note}>{t("diff_preview_not_text")}</div>;
  }
  return (
    <div className={styles.rendered}>
      {file.truncated && (
        <p className={styles.note}>
          {t("diff_preview_truncated", { size: formatBytes(file.size_bytes) })}
        </p>
      )}
      <ChooseAvailableContext.Provider value={false}>
        <MessageMarkdown content={file.content} />
      </ChooseAvailableContext.Provider>
    </div>
  );
}
