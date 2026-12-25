import { memo, useEffect, useMemo, useState } from "react";
import { getCachedHighlight, highlightCode } from "../../utils/highlight";
import type { DiffLine } from "../../types/diff";
import type { DiffViewMode } from "../../types";
import { markHtml, sideBySide, spansOf, type SideBySideRow, type Span } from "./changesModel";
import styles from "./ChangesView.module.css";

/** So many lines are laid out and colored together, once they come near. */
const CHUNK = 50;
const LINE_HEIGHT = 20;

interface ChangedLinesProps {
  lines: DiffLine[];
  language: string | null;
  mode: DiffViewMode;
  /** All of the file is new: nothing to tell apart. */
  plain?: boolean;
}

/** The lines of a hunk, or unchanged ones around it. */
export const ChangedLines = memo(function ChangedLines({
  lines,
  language,
  mode,
  plain = false,
}: ChangedLinesProps) {
  const spans = useMemo(() => (plain ? new Map<number, Span>() : spansOf(lines)), [lines, plain]);
  const chunks = useMemo(() => {
    const all: { lines: DiffLine[]; spans: Map<number, Span> }[] = [];
    for (let at = 0; at < lines.length; at += CHUNK) {
      const own = new Map<number, Span>();
      const part = lines.slice(at, at + CHUNK);
      part.forEach((_, i) => {
        const span = spans.get(at + i);
        if (span) own.set(i, span);
      });
      all.push({ lines: part, spans: own });
    }
    return all;
  }, [lines, spans]);
  return chunks.map((chunk, i) => (
    <Chunk key={i} {...chunk} language={language} mode={plain ? "Unified" : mode} plain={plain} />
  ));
});

interface ChunkProps {
  lines: DiffLine[];
  spans: ReadonlyMap<number, Span>;
  language: string | null;
  mode: DiffViewMode;
  plain: boolean;
}

const Chunk = memo(function Chunk({ lines, spans, language, mode, plain }: ChunkProps) {
  const html = useHighlighted(lines, language);
  const htmlOf = useMemo(() => new Map(lines.map((line, i) => [line, html?.[i]])), [lines, html]);
  const rows = useMemo(
    () => (mode === "SideBySide" ? sideBySide(lines, spans) : null),
    [mode, lines, spans],
  );
  const height = (rows ?? lines).length * LINE_HEIGHT;
  return (
    <div className={styles.chunk} style={{ containIntrinsicBlockSize: `auto ${height}px` }}>
      {rows
        ? rows.map((row, i) => <Pair key={i} row={row} htmlOf={htmlOf} />)
        : lines.map((line, i) => (
            <div key={i} className={styles.line} data-change={plain ? undefined : kindOf(line)}>
              {!plain && <span className={styles.number}>{line.old_line_number}</span>}
              <span className={styles.number}>{line.new_line_number}</span>
              <Code content={line.content} html={html?.[i]} span={spans.get(i)} />
            </div>
          ))}
    </div>
  );
});

function Pair({
  row: { left, right, leftSpan, rightSpan },
  htmlOf,
}: {
  row: SideBySideRow;
  htmlOf: ReadonlyMap<DiffLine, string | undefined>;
}) {
  const side = (line: DiffLine | null, number: number | null | undefined, span?: Span) => (
    <div className={styles.line} data-change={line ? kindOf(line) : "none"}>
      <span className={styles.number}>{number}</span>
      {line && <Code content={line.content} html={htmlOf.get(line)} span={span} />}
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

function Code({ content, html, span }: { content: string; html?: string; span?: Span }) {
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
function useHighlighted(lines: DiffLine[], language: string | null): string[] | null {
  const code = useMemo(() => lines.map(({ content }) => content).join("\n"), [lines]);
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
