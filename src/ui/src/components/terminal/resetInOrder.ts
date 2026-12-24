import type { Terminal } from "@xterm/xterm";

/** Clear a terminal after the output that was written so far. xterm parses
 *  writes later, so `term.reset()` alone would run ahead of them, and old
 *  output would end up in what is written next. */
export function resetInOrder(term: Terminal): void {
  term.write("", () => term.reset());
}
