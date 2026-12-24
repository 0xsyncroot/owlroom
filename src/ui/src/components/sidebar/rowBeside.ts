import { ROW_SPACE, wantRow } from "../../hooks/useWindowedRows";

/** Rows that come and go while this looks end the search. */
const TRIES = 8;

/**
 * The next row above or below `from` in a list of which only the rows in
 * sight exist: it makes the one it finds. Without `from`, the first or the
 * last row.
 */
export function rowBeside(
  list: ParentNode,
  from: Element | null,
  step: 1 | -1,
  rows: string,
): HTMLElement | null {
  for (let tries = 0; tries < TRIES; tries += 1) {
    const marks = [...list.querySelectorAll<HTMLElement>(`${rows}, ${ROW_SPACE}`)];
    const mark = marks[from ? marks.indexOf(from as HTMLElement) + step : step > 0 ? 0 : marks.length - 1];
    if (!mark || !mark.matches(ROW_SPACE)) return mark ?? null;
    wantRow(mark, step > 0 ? "first" : "last");
  }
  return null;
}
