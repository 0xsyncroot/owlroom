import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { openUrl } from "../../services/tauri";
import { getTerminalMinContrast, getTerminalTheme } from "../../utils/theme";
import { keepSameRows, paceDrawing } from "./terminalDrawing";
import { loadTerminalFont } from "./terminalFont";
import { trimSelectionTrailingWhitespace } from "./terminalSelection";
import "@xterm/xterm/css/xterm.css";

// Owlroom scales the whole UI by setting `zoom` on <html> (theme.ts ::
// applyUserFonts). xterm.js measures cell height with `offsetHeight`
// (layout pixels, unzoomed) but mouse events and getBoundingClientRect
// return zoomed pixels — every click is then off by the zoom factor and
// selection / WebLinksAddon hits land on the wrong row (issue 547).
//
// Fix: undo the page zoom on the terminal container so xterm's subtree
// runs at 1:1 between layout and viewport coords, then bump the xterm
// font-size by the same factor so the terminal still renders at the
// user's chosen visual size. Returns 1 when no zoom is set, in which
// case the helpers below are no-ops.
export function getRootZoom(): number {
  const z = parseFloat(document.documentElement.style.zoom);
  return Number.isFinite(z) && z > 0 ? z : 1;
}

export function terminalFontFamily(): string {
  return (
    getComputedStyle(document.documentElement).getPropertyValue("--font-mono").trim() ||
    "monospace"
  );
}

export interface TerminalView {
  term: Terminal;
  fit: FitAddon;
  search: SearchAddon;
  /** The `copy` listener on the container, for removing it. */
  handleCopy: (ev: ClipboardEvent) => void;
  /** Resolves when the letters have their real size, or after a second. */
  fontReady: Promise<void>;
}

/**
 * Open an xterm in `container` with the app's theme, font, links, search
 * and copy behaviour. Shared by the terminal tabs and the Claude session.
 */
export function createTerminalView(
  container: HTMLDivElement,
  options: {
    fontSize: number;
    keyHandler: (ev: KeyboardEvent) => boolean;
    /** The font arrived later, so another size may fit now. */
    onFontMeasured: () => void;
  },
): TerminalView {
  const term = new Terminal({
    fontSize: options.fontSize,
    fontFamily: terminalFontFamily(),
    theme: getTerminalTheme(),
    minimumContrastRatio: getTerminalMinContrast(),
    // Unlock `term.unicode.activeVersion`, which the Unicode 11 addon
    // below needs to register Unicode 11+ width rules. Required as of
    // xterm.js v5+; without it, switching versions throws.
    allowProposedApi: true,
  });
  const fit = new FitAddon();
  const links = new WebLinksAddon((_event, url) => {
    void openUrl(url);
  });
  // Search addon: surfaces decorations for matches in scrollback and
  // exposes findNext/findPrevious + onDidChangeResults. Match colors
  // come from the active theme's --terminal-search-* tokens (see
  // theme.css). Each pane gets its own addon — searches are scoped
  // to a single xterm buffer, so we cannot share one across panes.
  const search = new SearchAddon();
  term.loadAddon(fit);
  term.loadAddon(links);
  term.loadAddon(search);
  // xterm.js defaults to Unicode 6 width tables, where most emoji
  // (including starship's status glyphs — 💀, 🔋, etc.) are 1 cell.
  // PSReadLine, ConPTY, Windows Terminal, iTerm2, and pretty much
  // every modern shell consider those same emoji 2 cells. The
  // disagreement shifts the cursor by 1 column for every wide-glyph
  // prompt character; when PSReadLine then re-renders the input line
  // after each keystroke (syntax highlight / predictive intellisense),
  // the first re-render writes at the wrong column and leaves a
  // 1-cell-shifted "ghost" copy of the first typed character — the
  // user-visible symptom is "typing `clear` shows `cclear`" with
  // PSReadLine's actual buffer unaffected. Activating Unicode 11 width
  // rules makes xterm.js agree with PSReadLine on glyph widths.
  term.loadAddon(new Unicode11Addon());
  term.unicode.activeVersion = "11";
  term.attachCustomKeyEventHandler(options.keyHandler);
  term.open(container);
  const drawing = [keepSameRows(term), paceDrawing(term)];
  term.loadAddon({ activate: () => {}, dispose: () => drawing.forEach((stop) => stop()) });
  const fontReady = loadTerminalFont(term, options.onFontMeasured);

  const handleCopy = (ev: ClipboardEvent) => {
    if (!term.hasSelection()) return;
    const { clipboardData } = ev;
    if (!clipboardData) return;
    ev.preventDefault();
    clipboardData.setData(
      "text/plain",
      trimSelectionTrailingWhitespace(term.getSelection()),
    );
  };
  container.addEventListener("copy", handleCopy);
  return { term, fit, search, handleCopy, fontReady };
}
