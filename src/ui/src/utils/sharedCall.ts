const onTheWay = new Map<string, Promise<unknown>>();

/** Several places that ask Rust the same thing at the same moment, as when
 *  another session is shown, share one answer. Only for calls that change
 *  nothing. */
export function sharedCall<T>(command: string, args: unknown, ask: () => Promise<T>): Promise<T> {
  const key = `${command} ${JSON.stringify(args)}`;
  const asked = onTheWay.get(key) as Promise<T> | undefined;
  if (asked) return asked;
  const answer = ask();
  onTheWay.set(key, answer);
  const over = () => void onTheWay.delete(key);
  answer.then(over, over);
  return answer;
}
