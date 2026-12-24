import { Terminal } from "@xterm/xterm";
import { expect, it } from "vitest";
import { resetInOrder } from "./resetInOrder";

it("clears output that was still waiting, and nothing that comes later", async () => {
  const term = new Terminal({ cols: 40, rows: 5 });
  term.write("old\r\n".repeat(20));
  resetInOrder(term);
  await new Promise<void>((done) => term.write("new", done));
  const { active } = term.buffer;
  expect(active.getLine(0)?.translateToString(true)).toBe("new");
  expect(active.length).toBe(5);
});
