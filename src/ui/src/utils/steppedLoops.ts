import { subscribeSecond } from "../hooks/useNow";

// A CSS animation that loops for ever makes the browser build a frame 60
// times a second, even a `step-end` one that changes once a second. Without a
// GPU every frame paints and copies the whole window: that is most of the work
// of a session that runs.
//
// So the looping animations of the app are written in CSS as usual, and this
// pauses them and moves them on by one second at a time, together with
// everything that counts seconds: one frame a second for all that moves. A
// loop therefore shows what it has at 0s, 1s, 2s and so on: give it a whole
// number of seconds, and pictures that differ there. What doesn't change in a
// step, or can't be seen, isn't touched.
//
// One kind needs more: a loop that goes on evenly (`linear`), such as the sign
// that Claude works, which jerks at one picture a second. It gets as many as it
// takes to look smooth, and no more: its dots go half a pixel from one to the
// next. Every other loop stays at one a second.

export const LOOP_STEP_MS = 1000;
export const EVEN_PICTURES_A_SECOND = 15;

interface Loop {
  delay: number;
  duration: number;
  /** Where in a round the picture changes, from 0 to 1. Null: all the time. */
  changes: number[] | null;
  /** It goes on at the same pace all the time. */
  even: boolean;
  /** What shows now: how many of `changes` are over. */
  shown: number | null;
}

/** Null for an animation that ends by itself. */
const loops = new WeakMap<Animation, Loop | null>();
let steps = 0;
let stopSeconds: (() => void) | null = null;
/** The even loops that can be seen, as of the last second. */
let evenLoops: [Animation, Loop][] = [];
let evenTimer: ReturnType<typeof setInterval> | null = null;

const JUMPS = /^(step-end|steps\(1(, *(jump-)?end)?\))$/;

function framesOf({ effect }: Animation): ComputedKeyframe[] {
  return (effect as KeyframeEffect | null)?.getKeyframes?.() ?? [];
}

/** The moments of an animation that jumps from picture to picture. */
function changesOf(frames: ComputedKeyframe[]): number[] | null {
  if (frames.length === 0 || !frames.every(({ easing }) => JUMPS.test(easing))) return null;
  return frames.map((frame) => frame.computedOffset);
}

function isEven(frames: ComputedKeyframe[]): boolean {
  return frames.length > 0 && frames.every(({ easing }) => easing === "linear");
}

/** Not under something that covers it. An animation may hide its own element:
 *  what is around it, or around the picture it is part of, counts. */
function canBeSeen({ effect }: Animation): boolean {
  const target = (effect as KeyframeEffect | null)?.target;
  const around = (target?.closest("svg") ?? target)?.parentElement;
  return around?.checkVisibility?.({ visibilityProperty: true }) ?? true;
}

function loopOf(animation: Animation): Loop | null {
  const known = loops.get(animation);
  if (known !== undefined) return known;
  const timing = animation.effect?.getTiming();
  const duration = Number(timing?.duration);
  const frames = framesOf(animation);
  const loop =
    timing?.iterations === Infinity && duration > 0
      ? { delay: timing.delay ?? 0, duration, changes: changesOf(frames), even: isEven(frames), shown: null }
      : null;
  loops.set(animation, loop);
  if (loop) animation.pause();
  return loop;
}

/** Where a loop stands after `step` steps. Always in the same round: a new
 *  one sends an `animationiteration` event per element to React. That is the
 *  first round that starts at 0 or later, because before 0 an animation with
 *  a negative delay has no effect at all. A moment into the step, so rounding
 *  never lands before a change that falls on it. */
export function loopTime(step: number, { delay, duration }: Pick<Loop, "delay" | "duration">): number {
  const round = Math.ceil(Math.max(0, -delay) / duration) * duration;
  const active = step * LOOP_STEP_MS + 5 - delay;
  return delay + round + (((active % duration) + duration) % duration);
}

function stopEven(): void {
  if (evenTimer !== null) clearInterval(evenTimer);
  evenTimer = null;
}

function moveEven(): void {
  // The next second that counts starts it again.
  if (document.visibilityState === "hidden") return stopEven();
  // By the clock: a picture that comes late is still in the right place.
  const step = performance.now() / LOOP_STEP_MS;
  for (const [animation, loop] of evenLoops) animation.currentTime = loopTime(step, loop);
}

function stopClock(): void {
  stopSeconds?.();
  stopSeconds = null;
}

function moveLoops(): void {
  let looping = false;
  // Every look before the first change: a look after one has the browser work
  // out all styles again.
  const moves: (() => void)[] = [];
  evenLoops = [];
  for (const animation of document.getAnimations()) {
    const loop = loopOf(animation);
    if (!loop) continue;
    looping = true;
    if (!canBeSeen(animation)) continue;
    if (loop.even) {
      evenLoops.push([animation, loop]);
      continue;
    }
    const time = loopTime(steps, loop);
    if (loop.changes) {
      const at = ((time - loop.delay) % loop.duration) / loop.duration;
      const shown = loop.changes.filter((change) => change <= at).length;
      if (shown === loop.shown) continue;
      loop.shown = shown;
    }
    moves.push(() => {
      animation.currentTime = time;
    });
  }
  for (const move of moves) move();
  if (evenLoops.length === 0) stopEven();
  else {
    moveEven();
    evenTimer ??= setInterval(moveEven, 1000 / EVEN_PICTURES_A_SECOND);
  }
  if (!looping) stopClock();
}

function startClock(): void {
  stopSeconds ??= subscribeSecond(() => {
    steps += 1;
    moveLoops();
  });
}

/** Drive every looping CSS animation in the page. Called once, at the start. */
export function installSteppedLoops(): void {
  if (typeof document.getAnimations !== "function") return;
  let pending = false;
  document.addEventListener("animationstart", () => {
    // Many start together: a list of running sessions, eight cells each.
    if (pending) return;
    pending = true;
    requestAnimationFrame(() => {
      pending = false;
      startClock();
      moveLoops();
    });
  });
}
