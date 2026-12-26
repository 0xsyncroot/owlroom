// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Terminal } from "@xterm/xterm";
import { keepSameRows, paceDrawing } from "./terminalDrawing";

const text = (data: string | Uint8Array) =>
  typeof data === "string" ? data : new TextDecoder().decode(data);
const bytes = (data: string) => new TextEncoder().encode(data);

describe("keepSameRows", () => {
  const span = (words: string, color = "") => {
    const el = document.createElement("span");
    el.textContent = words;
    if (color) el.style.color = color;
    return el;
  };
  const terminal = () => {
    const element = document.createElement("div");
    element.innerHTML = '<div class="xterm-rows"><div></div><div></div></div>';
    const rows = element.firstElementChild as HTMLElement;
    return { term: { element } as unknown as Terminal, rows };
  };

  it("leaves a row alone that would look the same", () => {
    const { term, rows } = terminal();
    const stop = keepSameRows(term);
    const row = rows.children[0]!;
    const first = span("Reading", "red");
    row.replaceChildren(first, span(" files"));
    row.replaceChildren(span("Reading", "red"), span(" files"));
    expect(row.firstChild).toBe(first);
    stop();
  });

  it("draws other words, another color, more and nothing", () => {
    const { term, rows } = terminal();
    const stop = keepSameRows(term);
    const row = rows.children[0]!;
    for (const next of [
      [span("a")],
      [span("b")],
      [span("b", "red")],
      [span("b", "red"), span("c")],
      [span("b", "red")],
      [],
    ]) {
      const wanted = next.map((el) => el.outerHTML).join("");
      row.replaceChildren(...next);
      expect(row.innerHTML).toBe(wanted);
    }
    stop();
  });

  it("also knows the rows of a larger terminal", async () => {
    const { term, rows } = terminal();
    const stop = keepSameRows(term);
    const row = rows.appendChild(document.createElement("div"));
    await Promise.resolve();
    const first = span("new");
    row.replaceChildren(first);
    row.replaceChildren(span("new"));
    expect(row.firstChild).toBe(first);
    stop();
  });
});

describe("paceDrawing", () => {
  let written: string[];
  let type: () => void;
  let render: () => void;
  let term: Terminal;
  let painted: () => void;

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "performance"] });
    vi.stubGlobal(
      "MessageChannel",
      class {
        port1 = { onmessage: null as (() => void) | null, close: () => {} };
        port2 = { postMessage: () => (painted = () => this.port1.onmessage?.()) };
      },
    );
    written = [];
    const off = { dispose: () => {} };
    term = {
      write: (data: string | Uint8Array, done?: () => void) => {
        written.push(text(data));
        done?.();
      },
      reset: () => written.push("<reset>"),
      clear: () => written.push("<clear>"),
      onRender: (listener: () => void) => ((render = listener), off),
      onData: (listener: () => void) => ((type = listener), off),
    } as unknown as Terminal;
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  /** A drawing that takes this long. */
  const draw = (ms: number) => {
    render();
    vi.advanceTimersByTime(ms);
    painted();
  };

  it("shows what comes after a pause at once", () => {
    paceDrawing(term);
    term.write(bytes("a"));
    expect(written).toEqual(["a"]);
  });

  it("joins a stream, and more of it on a slow computer", () => {
    paceDrawing(term);
    draw(3);
    for (const part of ["a", "b"]) term.write(bytes(part));
    vi.advanceTimersByTime(29);
    expect(written).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(written).toEqual(["a", "b"]);

    draw(40);
    term.write(bytes("c"));
    vi.advanceTimersByTime(79);
    expect(written).toEqual(["a", "b"]);
    vi.advanceTimersByTime(1);
    expect(written).toEqual(["a", "b", "c"]);

    draw(2000);
    term.write(bytes("d"));
    vi.advanceTimersByTime(100);
    expect(written).toEqual(["a", "b", "c", "d"]);
  });

  it("never lets the answer to a key wait", () => {
    paceDrawing(term);
    draw(40);
    term.write(bytes("a"));
    type();
    expect(written).toEqual(["a"]);
    term.write(bytes("b"));
    expect(written).toEqual(["a", "b"]);
    vi.advanceTimersByTime(301);
    draw(40);
    term.write(bytes("c"));
    expect(written).toEqual(["a", "b"]);
  });

  it("keeps the order with everything else that is written", () => {
    paceDrawing(term);
    const later = (part: string) => (draw(40), term.write(bytes(part)));
    later("a");
    term.write("words");
    later("b");
    const done = vi.fn();
    term.write(bytes("snapshot"), done);
    expect(done).toHaveBeenCalledOnce();
    later("c");
    term.reset();
    later("d");
    term.clear();
    expect(written).toEqual(
      ["a", "words", "b", "snapshot", "c", "<reset>", "d", "<clear>"],
    );
  });

  it("writes nothing into a terminal that is gone", () => {
    const stop = paceDrawing(term);
    draw(40);
    term.write(bytes("a"));
    stop();
    vi.advanceTimersByTime(500);
    expect(written).toEqual([]);
  });
});
