import { memo, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { getCachedHighlight, highlightCode } from "../../utils/highlight";
import type { DiffLine } from "../../types/diff";
import type { DiffViewMode } from "../../types";
import {
  markHtml,
  shownLine,
  sideBySide,
  spansOf,
  type ShownLine,
  type SideBySideRow,
  type Span,
} from "./changesModel";
import { useNearby } from "./nearby";
import styles from "./ChangesView.module.css";

/** So many lines are drawn and colored together, once they come near. */
const CHUNK = 50;
/** The first lines of a file are there with it, not a moment later. */
export const FIRST_LINES = 100;
/** Letters of a chunk that get colors: more takes the highlighter too long. */
const MANY_LETTERS = 20_000;
const LINE_HEIGHT = 20;
/** Letters on one row, about. Only for the height of what was never drawn. */
const ROW_LETTERS = 100;

/** How high the chunks were, by their first line. */
const heights: Record<DiffViewMode, WeakMap<object, number>> = {
  Unified: new WeakMap(),
  SideBySide: new WeakMap(),
};

const heightOf = ({ content }: ShownLine) =>
  Math.max(1, Math.ceil(content.length / ROW_LETTERS)) * LINE_HEIGHT;

interface ChangedLinesProps {
  lines: DiffLine[];
  language: string | null;
  mode: DiffViewMode;
  /** All of the file is new: nothing to tell apart. */
  plain?: boolean;
  /** How many lines of the file are above them. */
  above?: number;
}

/** The lines of a hunk, or unchanged ones around it. */
export const ChangedLines = memo(function ChangedLines({
  lines,
  language,
  mode,
  plain = false,
  above = 0,
}: ChangedLinesProps) {
  const shown = useMemo(() => lines.map(shownLine), [lines]);
  const spans = useMemo(() => (plain ? new Map<number, Span>() : spansOf(shown)), [shown, plain]);
  const chunks = useMemo(() => {
    const all: { of: DiffLine; lines: ShownLine[]; spans: Map<number, Span> }[] = [];
    for (let at = 0; at < lines.length; at += CHUNK) {
      const own = new Map<number, Span>();
      const part = shown.slice(at, at + CHUNK);
      part.forEach((_, i) => {
        const span = spans.get(at + i);
        if (span) own.set(i, span);
      });
      all.push({ of: lines[at], lines: part, spans: own });
    }
    return all;
  }, [lines, shown, spans]);
  const how = plain ? "Unified" : mode;
  return chunks.map((chunk, i) => (
    <Chunk
      key={`${how}-${i}`}
      {...chunk}
      isFirst={above + i * CHUNK < FIRST_LINES}
      language={language}
      mode={how}
      plain={plain}
    />
  ));
});

interface ChunkProps extends DrawnChunkProps {
  /** Stands for this chunk also after the file was drawn anew. */
  of: DiffLine;
  isFirst: boolean;
}

/** Only as high as its lines while nobody can see them. */
const Chunk = memo(function Chunk({ of, isFirst, ...chunk }: ChunkProps) {
  const { ref, near, height } = useNearby<HTMLDivElement>(heights[chunk.mode], of);
  if (near ?? isFirst) {
    return (
      <div ref={ref}>
        <DrawnChunk {...chunk} />
      </div>
    );
  }
  const guess = () => chunk.lines.reduce((sum, line) => sum + heightOf(line), 0);
  return <div ref={ref} style={{ height: height ?? guess() }} />;
});

interface DrawnChunkProps {
  lines: ShownLine[];
  spans: ReadonlyMap<number, Span>;
  language: string | null;
  mode: DiffViewMode;
  plain: boolean;
}

const DrawnChunk = memo(function DrawnChunk({ lines, spans, language, mode, plain }: DrawnChunkProps) {
  const html = useHighlighted(lines, language);
  const htmlOf = useMemo(() => new Map(lines.map((line, i) => [line, html?.[i]])), [lines, html]);
  const rows = useMemo(
    () => (mode === "SideBySide" ? sideBySide(lines, spans) : null),
    [mode, lines, spans],
  );
  return rows
    ? rows.map((row, i) => <Pair key={i} row={row} htmlOf={htmlOf} />)
    : lines.map((line, i) => (
        <div key={i} className={styles.line} data-change={plain ? undefined : kindOf(line)}>
          {!plain && <span className={styles.number}>{line.old_line_number}</span>}
          <span className={styles.number}>{line.new_line_number}</span>
          <Code line={line} html={html?.[i]} span={spans.get(i)} />
        </div>
      ));
});

function Pair({
  row: { left, right, leftSpan, rightSpan },
  htmlOf,
}: {
  row: SideBySideRow;
  htmlOf: ReadonlyMap<DiffLine, string | undefined>;
}) {
  const side = (line: ShownLine | null, number: number | null | undefined, span?: Span) => (
    <div className={styles.line} data-change={line ? kindOf(line) : "none"}>
      <span className={styles.number}>{number}</span>
      {line && <Code line={line} html={htmlOf.get(line)} span={span} />}
    </div>
  );
  return (
    <div className={styles.pair}>
      {side(left, left?.old_line_number, leftSpan)}
      {side(right, right?.new_line_number, rightSpan)}
    </div>
  );
}

const kindOf = ({ line_type }: DiffLine) =>
  line_type === "Added" ? "added" : line_type === "Removed" ? "removed" : undefined;

function Code({ line, html, span }: { line: ShownLine; html?: string; span?: Span }) {
  const letters = <Letters content={line.content} html={html} span={span} />;
  if (!line.more) return letters;
  return (
    <div className={styles.cut}>
      {letters}
      <LeftOut count={line.more} />
    </div>
  );
}

/** Says that a line goes on. */
function LeftOut({ count }: { count: number }) {
  const { t } = useTranslation("chat");
  return <span className={styles.leftOut}>{t("changes_line_cut", { count })}</span>;
}

function Letters({ content, html, span }: { content: string; html?: string; span?: Span }) {
  if (html !== undefined) {
    const marked = span ? markHtml(html, span) : html;
    return <code className={styles.code} dangerouslySetInnerHTML={{ __html: marked }} />;
  }
  if (!span) return <code className={styles.code}>{content}</code>;
  return (
    <code className={styles.code}>
      {content.slice(0, span[0])}
      <mark>{content.slice(span[0], span[1])}</mark>
      {content.slice(span[1])}
    </code>
  );
}

/** The lines with their colors: read together, as one piece of code. */
function useHighlighted(lines: DiffLine[], fileLanguage: string | null): string[] | null {
  const code = useMemo(() => lines.map(({ content }) => content).join("\n"), [lines]);
  const language = code.length > MANY_LETTERS ? null : fileLanguage;
  const [done, setDone] = useState<{ code: string; html: string } | null>(null);
  useEffect(() => {
    if (!language || code.trim() === "") return;
    let over = false;
    void highlightCode(code, language).then((html) => {
      if (!over && html !== null) setDone({ code, html });
    });
    return () => {
      over = true;
    };
  }, [code, language]);
  const html = done?.code === code ? done.html : language ? getCachedHighlight(code, language) : null;
  return useMemo(() => {
    const own = html?.split("\n") ?? null;
    // Empty lines at the end come back without their own.
    return own && own.length <= lines.length ? own : null;
  }, [html, lines]);
}
