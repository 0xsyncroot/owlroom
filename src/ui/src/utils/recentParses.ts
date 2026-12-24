/** Enough for what is on screen in the last ten chats. */
const MAX_TEXTS = 400;
const MAX_CHARACTERS = 1_000_000;

export interface Recent<T> {
  /** What was made of `text` before, or `make()`. */
  get: (text: string, make: () => T) => T;
}

/** Keeps what was made of the texts that were used last. */
export function recentParses<T extends object>(
  maxTexts = MAX_TEXTS,
  maxCharacters = MAX_CHARACTERS,
): Recent<T> {
  const made = new Map<string, T>();
  let characters = 0;
  return {
    get(text, make) {
      const known = made.get(text);
      const value = known ?? make();
      // The last one used is the last one to go.
      if (known) made.delete(text);
      else characters += text.length;
      made.set(text, value);
      for (const oldest of made.keys()) {
        if (made.size <= maxTexts && characters <= maxCharacters) break;
        made.delete(oldest);
        characters -= oldest.length;
      }
      return value;
    },
  };
}
