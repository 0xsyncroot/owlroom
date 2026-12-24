import type { Terminal } from "@xterm/xterm";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { loadTerminalFont } from "./terminalFont";

const FAMILY = '"JetBrains Mono", monospace';

describe("loadTerminalFont", () => {
  let values: string[];
  let term: Terminal;
  const page = (fonts: object | undefined) => vi.stubGlobal("document", { fonts });

  beforeEach(() => {
    vi.useFakeTimers();
    values = [];
    const options = {
      fontSize: 13,
      get fontFamily() {
        return values.at(-1) ?? FAMILY;
      },
      set fontFamily(next: string) {
        values.push(next);
      },
    };
    term = { options } as unknown as Terminal;
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("loads the letters of both parts, then measures again with the same font", async () => {
    const load = vi.fn(() => Promise.resolve([]));
    page({ check: () => false, load });
    const measured = vi.fn();
    await loadTerminalFont(term, measured);
    expect(load).toHaveBeenCalledWith(`13px ${FAMILY}`, "aế");
    expect(values).toHaveLength(2);
    expect(values[0]).not.toBe(FAMILY);
    expect(values[1]).toBe(FAMILY);
    expect(measured).toHaveBeenCalledTimes(1);
  });

  it("does nothing when the font is there, or without a font list", async () => {
    page({ check: () => true });
    await loadTerminalFont(term);
    page(undefined);
    await loadTerminalFont(term);
    expect(values).toEqual([]);
  });

  it("holds nothing up for a font that is late, and still uses it", async () => {
    let arrive = () => {};
    page({ check: () => false, load: () => new Promise<void>((resolve) => (arrive = resolve)) });
    const measured = vi.fn();
    const ready = loadTerminalFont(term, measured);
    await vi.advanceTimersByTimeAsync(1000);
    await ready;
    expect(measured).not.toHaveBeenCalled();
    arrive();
    await vi.advanceTimersByTimeAsync(0);
    expect(measured).toHaveBeenCalledTimes(1);
  });
});
