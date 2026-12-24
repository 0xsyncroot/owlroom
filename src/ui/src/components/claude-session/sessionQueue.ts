const queues = new Map<string, Promise<void>>();

/**
 * Run a session's open and leave calls one after another. A terminal that
 * closes and opens again at once would otherwise leave the session it had
 * just joined.
 */
export function inSessionOrder<T>(sessionId: string, step: () => Promise<T>): Promise<T> {
  const run = (queues.get(sessionId) ?? Promise.resolve()).then(step);
  const settled = run.then(
    () => {},
    () => {},
  );
  queues.set(sessionId, settled);
  void settled.then(() => {
    if (queues.get(sessionId) === settled) queues.delete(sessionId);
  });
  return run;
}
