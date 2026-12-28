import { createContext, memo, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode, type SetStateAction } from "react";
import { useTranslation } from "react-i18next";
import { readWorkspaceFileForViewer } from "../../services/tauri";
import type { FileContent } from "../../services/tauri";
import type { DiffHunk, DiffViewMode, FileDiff } from "../../types/diff";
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
import { ChangedLines, FIRST_LINES } from "./ChangedLines";
import {
  changeKey,
  countChanged,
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
import { useNearby } from "./nearby";
import { useFileDiff, type DiffPlace } from "./useFileDiff";
import styles from "./ChangesView.module.css";

const MARKDOWN = /\.(md|markdown)$/i;
/** More changed lines than this are shown when somebody asks for them. */
const MANY_LINES = 1500;
/** How many unchanged lines come with one press. */
const MORE_LINES = 200;
const LINE_HEIGHT = 20;
const HEAD_HEIGHT = 39;
const GAP_HEIGHT = 34;

const countOf = ({ additions, deletions }: Change["file"]) => (additions ?? 0) + (deletions ?? 0);
/** Room for lines that are not read yet. */
const roomFor = (lines: number) => Math.min(Math.max(lines, 1) + 6, 200) * LINE_HEIGHT;

/** What somebody chose for one file. */
interface Choices {
  folded: boolean | null;
  allWanted: boolean;
  rendered: boolean;
  /** Of each gap, how many lines next to the change below it are shown. The
   *  last one is what follows the file's last change. */
  opened: Readonly<Record<number, number>>;
}

interface FileProps {
  change: Change;
  place: DiffPlace;
  mode: DiffViewMode;
  /** Somebody asked for this one. */
  asked: boolean;
  grammarsReady: boolean;
  onOpenFile: (path: string) => void;
}

/** The list of files, see `useFileDiff`. Only the files that are drawn hear of
 *  a new one: as a property, all of them would be drawn again each time. */
export const SeenContext = createContext<unknown>(null);

interface FileSectionProps extends FileProps {
  isFirst: boolean;
}

const heights = new WeakMap<object, number>();

/** One changed file. While nobody can see it, only as high as it was: the
 *  choices stay here, everything else goes. */
export const FileSection = memo(function FileSection({ isFirst, ...file }: FileSectionProps) {
  const [choices, setChoices] = useState<Choices>({
    folded: null,
    allWanted: false,
    rendered: false,
    opened: {},
  });
  const [own] = useState(() => ({}));
  const { ref, near, height } = useNearby<HTMLElement>(heights, own);
  const { change, asked } = file;
  const key = changeKey(change);
  if (near ?? (isFirst || asked)) {
    return (
      <section ref={ref} className={styles.file} data-change-key={key}>
        <FileChanges
          {...file}
          near={near === true}
          choices={choices}
          setChoices={setChoices}
        />
      </section>
    );
  }
  const lines = countOf(change.file);
  const isClosed = change.file.status === "Deleted" || lines > MANY_LINES;
  const guess = HEAD_HEIGHT + (isClosed ? 0 : roomFor(lines));
  return <section ref={ref} data-change-key={key} style={{ height: height ?? guess }} />;
});

interface FileChangesProps extends FileProps {
  /** Close enough to be looked at soon. */
  near: boolean;
  choices: Choices;
  setChoices: (next: SetStateAction<Choices>) => void;
}

/** Its name, and the lines that changed. */
const FileChanges = memo(function FileChanges({
  change,
  place,
  mode,
  near,
  asked,
  grammarsReady,
  onOpenFile,
  choices: { folded, allWanted, rendered, opened },
  setChoices,
}: FileChangesProps) {
  const { t } = useTranslation("chat");
  const { t: tCommon } = useTranslation("common");
  const seen = useContext(SeenContext);
  const { file, layer, commit } = change;
  const { path, status } = file;
  const { name, dir } = splitChangePath(path);
  const known = countOf(file);
  const isDeleted = status === "Deleted";
  const isOpen = folded === null ? asked || !isDeleted : !folded;
  const isWanted = isOpen && !rendered && (known <= MANY_LINES || allWanted);
  const loaded = useFileDiff(change, place, near && isWanted, seen);
  const diff = loaded?.diff ?? null;
  // Git doesn't count the lines of a file that it doesn't know yet.
  const changedLines = useMemo(() => known || countChanged(diff?.hunks ?? []), [known, diff]);
  const choose = (next: Partial<Choices>) => setChoices((now) => ({ ...now, ...next }));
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
          onClick={() => choose({ folded: isOpen })}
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
            onClick={() => choose({ rendered: !rendered, folded: false })}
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
      ) : changedLines > MANY_LINES && !allWanted ? (
        <div className={styles.note}>
          <Button size="sm" variant="ghost" onClick={() => choose({ allWanted: true })}>
            {t("changes_show_many", { count: changedLines })}
          </Button>
        </div>
      ) : loaded?.error ? (
        <div className={styles.note}>{t("diff_preview_failed", { error: loaded.error })}</div>
      ) : !diff ? (
        <div className={styles.waits} style={{ height: roomFor(changedLines) }} />
      ) : diff.is_binary ? (
        <div className={styles.note}>{t("diff_binary_changed")}</div>
      ) : diff.hunks.length === 0 ? (
        <div className={styles.note}>{t("diff_no_changes")}</div>
      ) : (
        <Hunks
          change={change}
          diff={diff}
          workspaceId={place.workspaceId}
          language={language}
          mode={mode}
          opened={opened}
          onOpenGap={(gap) =>
            setChoices((now) => ({
              ...now,
              opened: { ...now.opened, [gap]: (now.opened[gap] ?? 0) + MORE_LINES },
            }))
          }
        />
      )}
    </>
  );
});

const hunkHeights = new WeakMap<object, number>();

/** One of the places that changed, once it comes near: a file may have
 *  thousands of them. */
function Place({ hunk, isFirst, children }: { hunk: DiffHunk; isFirst: boolean; children: ReactNode }) {
  const { ref, near, height } = useNearby<HTMLDivElement>(hunkHeights, hunk);
  if (near ?? isFirst) return <div ref={ref}>{children}</div>;
  return <div ref={ref} style={{ height: height ?? GAP_HEIGHT + hunk.lines.length * LINE_HEIGHT }} />;
}

function Hunks({
  change,
  diff,
  workspaceId,
  language,
  mode,
  opened,
  onOpenGap,
}: {
  change: Change;
  diff: FileDiff;
  workspaceId: string;
  language: string | null;
  mode: DiffViewMode;
  opened: Choices["opened"];
  onOpenGap: (gap: number) => void;
}) {
  const { t } = useTranslation("chat");
  const { hunks } = diff;
  const plain = isNew(change);
  const gaps = useMemo(() => gapsBefore(hunks), [hunks]);
  const above = useMemo(() => linesAbove(hunks), [hunks]);
  const canRead = endsOnDisk(change) && !plain;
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
  const linesOf = ({ toOld }: Gap, from: number, to: number) =>
    known?.slice(from - 1, to).map((content, i) => unchanged(content, from + i, toOld)) ?? [];

  // Behind the part that was read there are more changes.
  const isWhole = !diff.truncated;
  const after = known && !plain && isWhole ? gapAfter(hunks, known.length) : null;
  const tail = after ? Math.min(opened[hunks.length] ?? 0, after.count) : 0;

  return (
    <div className={styles.lines}>
      {!isWhole && <p className={styles.part}>{t("changes_only_beginning")}</p>}
      {hunks.map((hunk, i) => {
        const gap = gaps[i];
        const shown = known ? Math.min(opened[i] ?? 0, gap.count) : 0;
        const end = gap.from + gap.count;
        return (
          <Place key={i} hunk={hunk} isFirst={above[i] < FIRST_LINES}>
            {gap.count - shown > 0 && (
              <GapRow
                label={t("changes_unmodified", { count: gap.count - shown })}
                place={placeOf(hunk.header)}
                icon={i === 0 ? "chevron-up" : "unfold"}
                onOpen={canRead ? () => onOpenGap(i) : undefined}
              />
            )}
            {shown > 0 && (
              <ChangedLines lines={linesOf(gap, end - shown, end - 1)} language={language} mode={mode} />
            )}
            <ChangedLines
              lines={hunk.lines}
              language={language}
              mode={mode}
              plain={plain}
              above={above[i]}
            />
          </Place>
        );
      })}
      {after && tail > 0 && (
        <ChangedLines lines={linesOf(after, after.from, after.from + tail - 1)} language={language} mode={mode} />
      )}
      {canRead && isWhole && (!after || after.count > tail) && (
        <GapRow label={t("changes_more_lines")} icon="chevron-down" onOpen={() => onOpenGap(hunks.length)} />
      )}
    </div>
  );
}

/** How many lines of the file are shown above each hunk. */
function linesAbove(hunks: DiffHunk[]): number[] {
  let sum = 0;
  return hunks.map(({ lines }) => {
    const above = sum;
    sum += lines.length;
    return above;
  });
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
