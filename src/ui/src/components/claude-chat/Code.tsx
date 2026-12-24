import { useEffect, useState } from "react";
import { getCachedHighlight, highlightCode } from "../../utils/highlight";
import { CodeBlock } from "../chat/CodeBlock";
import styles from "./Work.module.css";

/** Colouring more than this takes longer than reading its start. */
const COLOURED_CHARS = 40_000;

/** What went into a tool or came out of it, in the colours of its language.
 *  It is only on the page while its card is open. */
export function Code({
  text,
  language = null,
  prompt,
  failed,
}: {
  text: string;
  language?: string | null;
  /** A command as it is typed: with `$` before it. */
  prompt?: boolean;
  failed?: boolean;
}) {
  const coloured = language && text.length <= COLOURED_CHARS ? language : null;
  const [, redraw] = useState<string | null>(null);
  const html = coloured ? getCachedHighlight(text, coloured) : null;

  useEffect(() => {
    if (!coloured || getCachedHighlight(text, coloured) !== null) return;
    let gone = false;
    void highlightCode(text, coloured).then((done) => {
      if (!gone) redraw(done);
    });
    return () => {
      gone = true;
    };
  }, [text, coloured]);

  return (
    <CodeBlock
      collapsible
      className={styles.code}
      data-prompt-sign={prompt || undefined}
      data-failed={failed || undefined}
    >
      <Coloured html={html}>{text}</Coloured>
    </CodeBlock>
  );
}

/** With the plain text as its child, so that the block can count its lines. */
function Coloured({ html, children }: { html: string | null; children: string }) {
  return html === null ? <code>{children}</code> : <code dangerouslySetInnerHTML={{ __html: html }} />;
}
