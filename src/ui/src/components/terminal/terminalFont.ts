import type { Terminal } from "@xterm/xterm";

/** One letter from each bundled part of the font (see theme.css): the
 *  browser fetches a part only once a letter needs it. */
const SAMPLE = "aế";
const WAIT_LIMIT_MS = 1000;

/** Have xterm measure its letters again. It keeps the widths it measured
 *  until its font option changes, so set another value and put it back. */
function measureAgain(term: Terminal): void {
  const family = term.options.fontFamily;
  term.options.fontFamily = `${family}, monospace`;
  term.options.fontFamily = family;
}

/**
 * Load the font a terminal is set to, and measure its letters again once it
 * is there. Until then they have the widths of a stand-in font. Call it after
 * opening the terminal and after each change of its font.
 *
 * Resolves when the font is in use, or after a second without it, so that a
 * font that never comes holds nothing up.
 */
export function loadTerminalFont(term: Terminal, onMeasured?: () => void): Promise<void> {
  // Not in every test environment.
  const fonts: FontFaceSet | undefined = document.fonts;
  const font = `${term.options.fontSize}px ${term.options.fontFamily}`;
  try {
    if (!fonts || fonts.check(font, SAMPLE)) return Promise.resolve();
  } catch {
    // A font name the browser can't read: xterm falls back on its own.
    return Promise.resolve();
  }
  const loaded = fonts.load(font, SAMPLE).then(
    () => {
      measureAgain(term);
      onMeasured?.();
    },
    (error) => console.error("Failed to load the terminal font:", error),
  );
  return Promise.race([
    loaded,
    new Promise<void>((resolve) => setTimeout(resolve, WAIT_LIMIT_MS)),
  ]);
}
