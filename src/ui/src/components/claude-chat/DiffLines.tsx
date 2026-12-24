import { useEffect, useReducer } from "react";
import { MINUS } from "../../utils/format";
import { getCachedHighlight, highlightCode } from "../../utils/highlight";
import { languageForFile } from "../../utils/languageForFile";
import type { EditFileStat } from "../chat/editActivitySummary";
import styles from "./Work.module.css";

/** The lines an edit changed. */
export function DiffLines({ file }: { file: EditFileStat }) {
  const language = languageForFile(file.filePath);
  const [, redraw] = useReducer((n: number) => n + 1, 0);
  const lines = file.previewLines;

  useEffect(() => {
    if (!language) return;
    let cancelled = false;
    const missing = [...new Set(lines.map((l) => l.content))].filter(
      (content) => content.trim() && getCachedHighlight(content, language) == null,
    );
    if (missing.length === 0) return;
    void Promise.all(missing.map((content) => highlightCode(content, language))).then(() => {
      if (!cancelled) redraw();
    });
    return () => {
      cancelled = true;
    };
  }, [lines, language]);

  return (
    <div className={styles.diff}>
      {lines.map((line, i) => {
        const html = language ? getCachedHighlight(line.content, language) : null;
        return (
          <div key={i} className={styles.diffLine} data-type={line.type}>
            <span className={styles.diffSign}>
              {line.type === "added" ? "+" : line.type === "removed" ? MINUS : ""}
            </span>
            {html != null ? (
              <code dangerouslySetInnerHTML={{ __html: html }} />
            ) : (
              <code>{line.content}</code>
            )}
          </div>
        );
      })}
    </div>
  );
}
