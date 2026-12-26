import type { Terminal } from "@xterm/xterm";

// What a terminal costs is its drawing, above all on a computer without a
// GPU. Claude Code changes a line or two at a time, but xterm builds every
// row between the first and the last change anew, for each batch of output.

/** Often enough for text that runs by. */
const FRAME_MS = 33;
/** Of the time, a terminal draws at most one part in this many and one. */
const REST = 2;
/** The slowest computer still shows output this often. */
const LONGEST_WAIT_MS = 100;
/** Output this soon after a key is its answer, which never waits. */
const ANSWER_MS = 300;

/** Leave the rows as they are that would look the same as before. xterm fills
 *  a row with `replaceChildren`, whatever the reason to draw it was. */
export function keepSameRows(term: Terminal): () => void {
  const rows = term.element?.querySelector(".xterm-rows");
  if (!rows) return () => {};
  const watch = () => {
    for (const row of rows.children) {
      if (!Object.hasOwn(row, "replaceChildren")) row.replaceChildren = replaceIfOther;
    }
  };
  watch();
  // A larger terminal gets more rows.
  const observer = new MutationObserver(watch);
  observer.observe(rows, { childList: true });
  return () => observer.disconnect();
}

function replaceIfOther(this: Element, ...nodes: (Node | string)[]): void {
  const now = this.childNodes;
  const same =
    now.length === nodes.length &&
    nodes.every((node, at) => typeof node !== "string" && node.isEqualNode(now[at]));
  if (!same) Element.prototype.replaceChildren.apply(this, nodes);
}

/** Hand output to the terminal no faster than this computer draws it. What
 *  comes after a pause or answers a key goes in at once; in a stream, bytes
 *  join until the drawing before has cost less than a third of the time.
 *  Everything stays in order, so whoever writes needs not know. */
export function paceDrawing(term: Terminal): () => void {
  const write = term.write.bind(term);
  let held: Uint8Array[] = [];
  let timer: ReturnType<typeof setTimeout> | undefined;
  let due = 0;
  let answersUntil = 0;

  const flush = () => {
    clearTimeout(timer);
    timer = undefined;
    const all = held;
    held = [];
    for (const bytes of all) write(bytes);
  };
  term.write = (data, done) => {
    const now = performance.now();
    if (typeof data === "string" || done || now >= due || now < answersUntil) {
      flush();
      write(data, done);
      return;
    }
    held.push(data);
    timer ??= setTimeout(flush, due - now);
  };
  const { reset, clear } = term;
  term.reset = () => {
    flush();
    reset.call(term);
  };
  term.clear = () => {
    flush();
    clear.call(term);
  };

  // The browser lays out and paints after the rows are filled, and takes the
  // message after that.
  const painted = new MessageChannel();
  let began: number | null = null;
  painted.port1.onmessage = () => {
    if (began === null) return;
    const now = performance.now();
    const rest = Math.min((now - began) * REST, LONGEST_WAIT_MS);
    due = Math.max(began + FRAME_MS, now + rest);
    began = null;
  };
  const drawn = term.onRender(() => {
    if (began !== null) return;
    const now = performance.now();
    // When this frame began. A busy page begins late, which counts too.
    const frame = Number(document.timeline?.currentTime ?? now);
    began = Math.min(now, Math.max(frame, now - LONGEST_WAIT_MS));
    painted.port2.postMessage(null);
  });
  const typed = term.onData(() => {
    answersUntil = performance.now() + ANSWER_MS;
    flush();
  });

  return () => {
    clearTimeout(timer);
    drawn.dispose();
    typed.dispose();
    painted.port1.close();
  };
}
