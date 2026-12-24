/**
 * Main-thread façade for syntax highlighting via the Shiki worker.
 *
 * The first call lazily spawns the worker; subsequent calls reuse it. Results
 * are cached by `${lang}\0${code}` (after stripping trailing newlines, which
 * markdown's closing fence introduces and which would otherwise produce a
 * phantom selection line). The cache is an insertion-ordered LRU capped at
 * `CACHE_LIMIT` entries — generous enough that repeated renders during a
 * scroll never miss, small enough that long sessions can't exhaust memory.
 *
 * If the worker faults, all pending promises resolve with `null` and the
 * worker is terminated. The next call rebuilds it.
 */

import HighlightWorker from "../workers/highlight.worker?worker";

const CACHE_LIMIT = 500;
/** Shiki with its WASM and grammars takes tens of megabytes: it goes when no
 *  code came for this long, and comes back with the next. */
export const WORKER_IDLE_MS = 2 * 60_000;

const cache = new Map<string, string>();
const pending = new Map<number, (html: string | null) => void>();

let worker: Worker | null = null;
let nextId = 0;
let idleTimer: ReturnType<typeof setTimeout> | undefined;

/** Contributed by plugins; every new worker needs them again. */
const grammars = new Map<string, unknown>();

function cacheKey(lang: string, code: string): string {
  return `${lang}\0${code}`;
}

function trimTrailingNewline(code: string): string {
  let end = code.length;
  while (end > 0 && code.charCodeAt(end - 1) === 0x0a) end--;
  return end === code.length ? code : code.slice(0, end);
}

function bumpLru(key: string, value: string): void {
  if (cache.has(key)) cache.delete(key);
  cache.set(key, value);
  if (cache.size > CACHE_LIMIT) {
    const oldest = cache.keys().next().value;
    if (oldest !== undefined) cache.delete(oldest);
  }
}

function failAllPending(): void {
  for (const resolve of pending.values()) resolve(null);
  pending.clear();
}

function stopWorker(): void {
  clearTimeout(idleTimer);
  worker?.terminate();
  worker = null;
}

function getWorker(): Worker {
  clearTimeout(idleTimer);
  if (worker) return worker;
  const w = new HighlightWorker();
  w.addEventListener("message", (e: MessageEvent<{ id: number; html: string | null }>) => {
    const { id, html } = e.data;
    const resolve = pending.get(id);
    if (!resolve) return;
    pending.delete(id);
    resolve(html);
    if (pending.size === 0 && worker === w) idleTimer = setTimeout(stopWorker, WORKER_IDLE_MS);
  });
  w.addEventListener("error", () => {
    failAllPending();
    w.terminate();
    if (worker === w) worker = null;
  });
  worker = w;
  for (const [lang, grammar] of grammars) {
    w.postMessage({ type: "register-grammar", lang, grammar });
  }
  return w;
}

export function getCachedHighlight(code: string, lang: string): string | null {
  const trimmed = trimTrailingNewline(code);
  const key = cacheKey(lang, trimmed);
  const cached = cache.get(key);
  if (cached !== undefined) {
    bumpLru(key, cached);
    return cached;
  }
  return null;
}

export function highlightCode(code: string, lang: string): Promise<string | null> {
  const trimmed = trimTrailingNewline(code);
  const key = cacheKey(lang, trimmed);
  const cached = cache.get(key);
  if (cached !== undefined) {
    bumpLru(key, cached);
    return Promise.resolve(cached);
  }
  return new Promise((resolve) => {
    const id = nextId++;
    pending.set(id, (html) => {
      if (html != null) bumpLru(key, html);
      resolve(html);
    });
    getWorker().postMessage({ id, code: trimmed, lang });
  });
}

/**
 * Register a plugin-contributed TextMate grammar with the same worker
 * that serves [[highlightCode]]. Web Workers don't share Shiki state,
 * so the grammar must reach the worker that actually runs highlight
 * requests — otherwise plugin languages render as plain text in chat
 * and diff. Doesn't start a worker: a new one gets every grammar first, and
 * its `register-grammar` handler awaits its own `loadLanguage` so a
 * follow-up highlight for `lang` sees it loaded.
 */
export function registerGrammar(lang: string, grammar: unknown): void {
  grammars.set(lang, grammar);
  worker?.postMessage({ type: "register-grammar", lang, grammar });
}

// Reset module state when Vite hot-reloads this file in dev so we don't leak
// the previous Worker instance across HMR boundaries.
if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    failAllPending();
    stopWorker();
    cache.clear();
  });
}

/**
 * Tear down the highlight worker singleton, drop its caches, and
 * reset bookkeeping. Production callers use this to hot-reload
 * registered grammars: terminating the worker drops every grammar
 * Shiki had loaded, and the next `highlightCode` call lazily spins
 * up a fresh worker that re-receives only currently-registered
 * grammars.
 *
 * Used by `grammarRegistry.refreshGrammars` (issue 570) and by the
 * test suite via `__testing.reset` below.
 */
export function resetHighlighterWorker(): void {
  failAllPending();
  cache.clear();
  grammars.clear();
  stopWorker();
  nextId = 0;
}

// Test-only: expose the cache so unit tests can inspect/reset it.
export const __testing = {
  cache,
  pending,
  reset(): void {
    resetHighlighterWorker();
  },
};
