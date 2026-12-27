// @vitest-environment happy-dom

import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EVEN_PICTURES_A_SECOND, installSteppedLoops, LOOP_STEP_MS, loopTime } from "./steppedLoops";

function animation(iterations: number, delay = 0) {
  return {
    currentTime: null as number | null,
    pause: vi.fn(),
    effect: { getTiming: () => ({ iterations, delay, duration: LOOP_STEP_MS * 8 }) },
  };
}

let running: ReturnType<typeof animation>[] = [];
let visibility: DocumentVisibilityState = "visible";

function show(state: DocumentVisibilityState) {
  visibility = state;
  document.dispatchEvent(new Event("visibilitychange"));
}

describe("installSteppedLoops", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal("requestAnimationFrame", (run: () => void) => setTimeout(run, 0));
    vi.spyOn(document, "visibilityState", "get").mockImplementation(() => visibility);
    document.getAnimations = () => running as unknown as Animation[];
    installSteppedLoops();
  });

  afterEach(() => {
    running = [];
    vi.advanceTimersByTime(LOOP_STEP_MS);
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("moves loops one step at a time and leaves animations that end alone", () => {
    const loop = animation(Infinity);
    const once = animation(1);
    running = [loop, once];
    document.dispatchEvent(new Event("animationstart"));
    vi.advanceTimersByTime(0);
    const first = loop.currentTime!;
    vi.advanceTimersByTime(LOOP_STEP_MS);
    expect(loop.currentTime! - first).toBe(LOOP_STEP_MS);
    expect(loop.pause).toHaveBeenCalledTimes(1);
    expect(once.pause).not.toHaveBeenCalled();
    expect(once.currentTime).toBeNull();
  });

  it("touches a loop that jumps only when its picture changes", () => {
    const frame = (computedOffset: number) => ({ computedOffset, easing: "step-end" });
    const loop = animation(Infinity);
    const moves: number[] = [];
    Object.assign(loop.effect, { getKeyframes: () => [frame(0), frame(0.375), frame(1)] });
    Object.defineProperty(loop, "currentTime", { set: (time: number) => moves.push(time) });
    running = [loop];
    document.dispatchEvent(new Event("animationstart"));
    vi.advanceTimersByTime(LOOP_STEP_MS * 16);
    // Two pictures in a round, two rounds.
    expect(moves.length).toBeGreaterThanOrEqual(4);
    expect(moves.length).toBeLessThanOrEqual(5);
  });

  describe("a loop that goes on evenly", () => {
    const even = () => {
      const loop = animation(Infinity);
      const at: number[] = [];
      const frame = (computedOffset: number) => ({ computedOffset, easing: "linear" });
      Object.assign(loop.effect, { getKeyframes: () => [frame(0), frame(1)] });
      Object.defineProperty(loop, "currentTime", { set: (time: number) => at.push(time) });
      running = [loop];
      document.dispatchEvent(new Event("animationstart"));
      vi.advanceTimersByTime(0);
      return { loop, at };
    };

    it("gets small steps of the same size", () => {
      const { at } = even();
      at.length = 0;
      vi.advanceTimersByTime(LOOP_STEP_MS * 2);
      expect(at.length).toBeGreaterThanOrEqual(2 * EVEN_PICTURES_A_SECOND - 2);
      // The looks once a second fall on one of them.
      expect(at.length).toBeLessThanOrEqual(2 * EVEN_PICTURES_A_SECOND + 4);
      const steps = at.slice(1).map((time, i) => time - at[i]).filter((step) => step > 0);
      expect(Math.max(...steps)).toBeLessThan(LOOP_STEP_MS / EVEN_PICTURES_A_SECOND + 2);
    });

    it("has no timer while the window is hidden, and goes on afterwards", () => {
      const { at } = even();
      show("hidden");
      vi.advanceTimersByTime(LOOP_STEP_MS);
      expect(vi.getTimerCount()).toBe(0);
      at.length = 0;
      show("visible");
      vi.advanceTimersByTime(LOOP_STEP_MS);
      expect(at.length).toBeGreaterThan(EVEN_PICTURES_A_SECOND / 2);
    });

    it("stops while something covers it, and when it is gone", () => {
      const around = document.body.appendChild(document.createElement("div"));
      around.checkVisibility = () => false;
      const { loop, at } = even();
      Object.assign(loop.effect, { target: around.appendChild(document.createElement("i")) });
      vi.advanceTimersByTime(LOOP_STEP_MS);
      at.length = 0;
      vi.advanceTimersByTime(LOOP_STEP_MS * 2);
      expect(at).toEqual([]);
      around.checkVisibility = () => true;
      vi.advanceTimersByTime(LOOP_STEP_MS * 2);
      expect(at.length).toBeGreaterThan(EVEN_PICTURES_A_SECOND / 2);
      running = [];
      vi.advanceTimersByTime(LOOP_STEP_MS);
      expect(vi.getTimerCount()).toBe(0);
      around.remove();
    });

    it("is how the sign of work turns", () => {
      const css = readFileSync(join(__dirname, "../components/ui/WorkingSign.module.css"), "utf8");
      expect(css).toMatch(/animation:\s*workingTurn\s+\d+s\s+linear\s+infinite/);
    });
  });

  it("leaves a loop alone while something covers it", () => {
    const around = document.body.appendChild(document.createElement("div"));
    const target = around.appendChild(document.createElement("i"));
    const seen = vi.fn(() => false);
    around.checkVisibility = seen;
    const loop = animation(Infinity);
    Object.assign(loop.effect, { target });
    running = [loop];
    document.dispatchEvent(new Event("animationstart"));
    vi.advanceTimersByTime(LOOP_STEP_MS * 2);
    expect(loop.currentTime).toBeNull();
    seen.mockReturnValue(true);
    vi.advanceTimersByTime(LOOP_STEP_MS);
    expect(loop.currentTime).not.toBeNull();
    around.remove();
  });

  it("has no timer while the window is hidden or nothing loops", () => {
    running = [animation(Infinity)];
    document.dispatchEvent(new Event("animationstart"));
    vi.advanceTimersByTime(0);
    expect(vi.getTimerCount()).toBe(1);
    show("hidden");
    expect(vi.getTimerCount()).toBe(0);
    show("visible");
    expect(vi.getTimerCount()).toBe(1);
    running = [];
    vi.advanceTimersByTime(LOOP_STEP_MS);
    expect(vi.getTimerCount()).toBe(0);
  });
});

describe("loopTime", () => {
  // `--pulse-step`: the running glyph goes two cells on in a second.
  const pulse = LOOP_STEP_MS / 2;
  const duration = pulse * 8;
  // The delays of the running glyph's cells, and one that starts late.
  const delays = [0, 1, 2, 3, 4, 5, 6, 7].map((cell) => (cell - 8) * pulse);
  const litAt = (step: number) =>
    delays.flatMap((delay, cell) => {
      const active = loopTime(step, { delay, duration }) - delay;
      return (active % duration) / duration < 0.375 ? [cell] : [];
    });

  it.each([...delays, 0, 200])("is never before 0 and stays in one round (delay %d)", (delay) => {
    const rounds = new Set<number>();
    for (let step = 0; step < 40; step += 1) {
      const time = loopTime(step, { delay, duration });
      expect(time).toBeGreaterThanOrEqual(0);
      rounds.add(Math.floor((time - delay) / duration));
    }
    expect(rounds.size).toBe(1);
  });

  it("lights three neighbouring cells of the running glyph at every step", () => {
    for (let step = 0; step < 16; step += 1) {
      const lit = litAt(step);
      expect(lit).toHaveLength(3);
      expect(lit.some((c) => lit.includes((c + 1) % 8) && lit.includes((c + 2) % 8))).toBe(true);
    }
  });

  it("lights another side of the running glyph every second", () => {
    for (let step = 0; step < 8; step += 1) {
      const before = litAt(step);
      expect(litAt(step + 1).filter((cell) => before.includes(cell))).toHaveLength(1);
      expect(before.filter((cell) => cell % 2 === 0)).toHaveLength(2);
    }
  });

  it("knows the pace that theme.css gives the glyph", () => {
    const theme = readFileSync(join(__dirname, "../styles/theme.css"), "utf8");
    expect(theme).toMatch(new RegExp(`--pulse-step:\\s*${pulse}ms`));
  });

  it("shows both ends of a pulse, and every loop in the styles lasts whole seconds", () => {
    const at = (step: number) => loopTime(step, { delay: 0, duration: 2 * LOOP_STEP_MS });
    expect(at(0)).toBeCloseTo(0, -2);
    expect(at(1)).toBeCloseTo(LOOP_STEP_MS, -2);

    const root = join(__dirname, "..");
    const files = readdirSync(root, { recursive: true, encoding: "utf8" })
      .filter((file) => /\.(css|svg)$/.test(file));
    const loops = files.flatMap((file) =>
      [...readFileSync(join(root, file), "utf8").matchAll(/animation:[^;}]*\binfinite/g)]
        .map(([loop]) => `${file} ${loop}`)
        .filter((loop) => !loop.includes("var(--pulse-step)")),
    );
    expect(loops.length).toBeGreaterThan(5);
    expect(loops.filter((loop) => !/ [1-9]\d*s /.test(loop))).toEqual([]);
  });
});
