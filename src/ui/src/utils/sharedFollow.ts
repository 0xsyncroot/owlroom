/** Let several parts of the screen follow the same thing: the first one
 *  starts it, the last one stops it. With `keptMs` it goes on that long after
 *  the last one, so that a change of session, where one part goes and the same
 *  one comes, neither starts it over nor forgets what it knows. */
export function sharedFollow<K>(
  start: (key: K) => () => void,
  keptMs = 0,
): (key: K) => () => void {
  const running = new Map<
    K,
    { count: number; stop: () => void; later?: ReturnType<typeof setTimeout> }
  >();
  return (key) => {
    const one = running.get(key) ?? { count: 0, stop: start(key) };
    clearTimeout(one.later);
    one.count += 1;
    running.set(key, one);
    const end = () => {
      running.delete(key);
      one.stop();
    };
    return () => {
      one.count -= 1;
      if (one.count > 0) return;
      if (keptMs > 0) one.later = setTimeout(end, keptMs);
      else end();
    };
  };
}
