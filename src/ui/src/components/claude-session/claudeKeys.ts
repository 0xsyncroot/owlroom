import { resolveHotkeyAction, type KeybindingMap } from "../../hotkeys/bindings";
import type { HotkeyPlatform } from "../../hotkeys/platform";
import {
  shouldStopTerminalEventPropagation,
  terminalKeyAction,
} from "../terminal/terminalShortcuts";

/** What a key pressed in the Claude terminal does. */
export type ClaudeKeyAction =
  /** Claude gets it, as in any terminal. `keep`: the app must not react to
   *  it as well. */
  | { kind: "claude"; keep: boolean }
  /** Claude gets this text instead of the key. */
  | { kind: "send"; data: string }
  /** The app's own shortcut listener takes it. */
  | { kind: "app" }
  /** Neither reacts. */
  | { kind: "nothing" }
  | { kind: "copy" }
  | { kind: "paste" }
  | { kind: "open-search" }
  | { kind: "toggle-panel" }
  | { kind: "cycle"; direction: "prev" | "next" }
  | { kind: "zoom"; direction: "in" | "out" };

/** What a terminal sends for "new line, don't submit" (Alt+Enter), which
 *  Claude's own terminal setup binds Shift+Enter to. */
const NEW_LINE = "\x1b\r";

export function claudeKeyAction(
  ev: KeyboardEvent,
  keybindings: KeybindingMap,
  platform: HotkeyPlatform,
  hasSelection: boolean,
): ClaudeKeyAction {
  // Part of a character that is still being composed (Telex, kana, pinyin).
  if (ev.type !== "keydown" || ev.isComposing || ev.keyCode === 229) {
    return { kind: "claude", keep: false };
  }

  const action = terminalKeyAction(ev, keybindings);
  switch (action?.kind) {
    case "copy":
      // Ctrl+Shift+C without a selection must not reach Claude as Ctrl+C.
      return hasSelection ? action : { kind: "nothing" };
    case "paste":
    case "open-search":
    case "toggle-panel":
    case "cycle":
      return action;
    case "zoom":
      return action.scope === "ui"
        ? { kind: "app" }
        : { kind: "zoom", direction: action.direction };
    // These act on terminal panes; here they mean what they mean in a chat.
    case "new-tab":
    case "split-pane":
    case "close-pane":
    case "focus-pane":
    case "focus-chat":
      return { kind: "app" };
    case undefined:
      break;
  }

  const plain = !ev.altKey && !ev.metaKey;
  if (ev.key === "Enter" && ev.shiftKey && !ev.ctrlKey && plain) {
    return { kind: "send", data: NEW_LINE };
  }
  // Windows terminals copy a selection with Ctrl+C and paste with Ctrl+V.
  if (platform === "windows" && ev.ctrlKey && !ev.shiftKey && plain) {
    if (ev.code === "KeyC" && hasSelection) return { kind: "copy" };
    if (ev.code === "KeyV") return { kind: "paste" };
  }

  const appAction = resolveHotkeyAction(ev, "global", keybindings);
  return {
    kind: "claude",
    keep:
      shouldStopTerminalEventPropagation(ev) ||
      ev.key === "Escape" ||
      appAction === "global.dismiss-or-stop" ||
      appAction === "global.toggle-plan-mode",
  };
}
