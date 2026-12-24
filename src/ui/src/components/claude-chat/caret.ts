/** Where the text cursor is in a text field, and how to keep it in sight. */

interface Span {
  top: number;
  height: number;
}

/** How far to scroll so that the whole `line` is in `view`: as little as it
 *  takes, and in full lines, so that none is cut at the top. */
export function scrollToShow(line: Span, view: Span): number {
  if (line.top < view.top) return Math.max(0, line.top);
  const hidden = line.top + line.height - (view.top + view.height);
  if (hidden <= 0) return view.top;
  return Math.ceil((view.top + hidden) / line.height) * line.height;
}

/** The browser follows the text cursor itself, but stops when the letters are
 *  in sight: a mark above or a tail below can stay cut. */
const NEARLY = 6;

export function toFullLines(top: number, lineHeight: number): number {
  const full = Math.round(top / lineHeight) * lineHeight;
  return Math.abs(full - top) <= NEARLY ? full : top;
}

/** After a key moved the text cursor. */
export function showFullLines(field: HTMLTextAreaElement, lineHeight: number): void {
  const top = field.scrollTop;
  const next = toFullLines(top, lineHeight);
  if (next !== top) field.scrollTop = next;
}

const SAME_AS_FIELD = [
  "fontFamily",
  "fontSize",
  "fontWeight",
  "letterSpacing",
  "lineHeight",
  "paddingLeft",
  "paddingRight",
  "tabSize",
] as const;

/** The top of the line with the text cursor, inside the text. A text field
 *  doesn't tell, so its text is laid out once more. */
function caretTop(field: HTMLTextAreaElement, lineHeight: number): number {
  const at = field.selectionDirection === "backward" ? field.selectionStart : field.selectionEnd;
  const copy = document.createElement("div");
  const style = getComputedStyle(field);
  for (const name of SAME_AS_FIELD) copy.style[name] = style[name];
  Object.assign(copy.style, {
    position: "absolute",
    top: "0",
    left: "0",
    boxSizing: "border-box",
    width: `${field.clientWidth}px`,
    visibility: "hidden",
    whiteSpace: "pre-wrap",
    overflowWrap: "break-word",
  });
  copy.setAttribute("aria-hidden", "true");
  // The rest of the word decides whether the line breaks before it.
  const caret = document.createElement("span");
  caret.textContent = /^\S+/.exec(field.value.slice(at, at + 200))?.[0] ?? "\u200b";
  copy.append(field.value.slice(0, at), caret);
  field.parentElement?.append(copy);
  const top = Math.floor((caret.offsetTop + 1) / lineHeight) * lineHeight;
  copy.remove();
  return top;
}

/** Bring the line with the text cursor into view after something else than
 *  typing moved it out. Reads the layout: not while the page is drawn. */
export function revealCaret(field: HTMLTextAreaElement): void {
  if (field.scrollHeight <= field.clientHeight) return;
  const height = parseFloat(getComputedStyle(field).lineHeight);
  if (!height) return;
  const view = { top: field.scrollTop, height: field.clientHeight };
  const next = scrollToShow({ top: caretTop(field, height), height }, view);
  if (next !== view.top) field.scrollTop = next;
}

/** Replacing the text first takes the old one away, and the browser lays the
 *  page out in between: the field is one line high for an instant, and the
 *  conversation above it moves. Keep the height until the change is done. */
export function holdHeightWhileReplacing(field: HTMLTextAreaElement): () => void {
  let frame = 0;
  const release = () => {
    cancelAnimationFrame(frame);
    field.style.minHeight = "";
  };
  const hold = () => {
    if (field.selectionStart === field.selectionEnd) return;
    field.style.minHeight = `${field.offsetHeight}px`;
    // When nothing changes after all, no input event comes.
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(release);
  };
  field.addEventListener("beforeinput", hold);
  field.addEventListener("input", release);
  return () => {
    release();
    field.removeEventListener("beforeinput", hold);
    field.removeEventListener("input", release);
  };
}
