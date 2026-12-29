import type { SessionAgent } from "../../types/claudeSession";

/** Which of its two views a Claude session shows. */
export type ClaudeView = "chat" | "terminal";

export const DEFAULT_VIEW: ClaudeView = "chat";

/** The stored setting. Anything but "terminal" is the default. */
export function claudeViewSetting(stored: string | null): ClaudeView {
  return stored === "terminal" ? "terminal" : DEFAULT_VIEW;
}

/** Why the terminal came up by itself: Claude asks something at its start
 *  (trust, login), or a command that was sent opened a menu there. */
export type TerminalReason = "start" | "command";

export interface SessionViewState {
  /** By hand. Null follows the setting. */
  chosen: ClaudeView | null;
  called: TerminalReason | null;
  /** Went back to the chat by hand though this reason was not over. */
  declined: TerminalReason | null;
}

export const FRESH_VIEW: SessionViewState = { chosen: null, called: null, declined: null };

export function shownView(state: SessionViewState, byDefault: ClaudeView): ClaudeView {
  return state.called ? "terminal" : (state.chosen ?? byDefault);
}

export function chooseView(state: SessionViewState, view: ClaudeView): SessionViewState {
  return {
    chosen: view,
    called: null,
    declined: view === "chat" ? (state.called ?? state.declined) : null,
  };
}

export function callTerminal(state: SessionViewState, reason: TerminalReason): SessionViewState {
  return state.called || state.declined === reason ? state : { ...state, called: reason };
}

/** The reason is over: back to what was there before. */
export function reasonOver(state: SessionViewState, reason: TerminalReason): SessionViewState {
  if (state.called !== reason && state.declined !== reason) return state;
  return {
    ...state,
    called: state.called === reason ? null : state.called,
    declined: state.declined === reason ? null : state.declined,
  };
}

/** A command of Claude's own (`/model`), which may open a menu that only the
 *  terminal shows. A path like `/etc/hosts` is not one. */
export function isClaudeCommand(text: string): boolean {
  return /^\/[\w:.-]+(\s|$)/.test(text.trimStart());
}

/** Commands of Claude Code that open a menu or page in its terminal. Any other
 *  one that does is found out a moment later. */
const PANELS = new Set(
  "add-dir agents allowed-tools bashes checkpoint config continue cost hooks ide install-github-app login mcp memory model output-style permissions plugin plugins resume rewind settings skills stats status statusline tasks theme undo usage".split(" "),
);

export function opensPanel(command: string): boolean {
  const [, name, argument] = /^\/([\w:.-]+)(\s+\S)?/.exec(command.trim()) ?? [];
  // With an argument it does the thing itself. What it asks about a folder, the
  // app asks in its own dialog.
  return PANELS.has(name) && !argument;
}

/** What the app shows of a session of this machine by itself, in the place of
 *  the page that the command has in the terminal. */
export type OwnPanel = "model" | "mcp" | "skills" | "resume" | "rewind";

/** With the other names that Claude Code has for them. */
const OWN_PANELS: ReadonlyMap<string, OwnPanel> = new Map([
  ["/model", "model"],
  ["/mcp", "mcp"],
  ["/skills", "skills"],
  ["/resume", "resume"],
  ["/continue", "resume"],
  ["/rewind", "rewind"],
  ["/checkpoint", "rewind"],
  ["/undo", "rewind"],
]);

/** Only Claude keeps its conversations where the app can list them, and
 *  Antigravity doesn't say which skills it has. */
const LACKS: Record<SessionAgent, readonly OwnPanel[]> = {
  claude: [],
  codex: ["resume", "rewind"],
  antigravity: ["skills", "resume", "rewind"],
};

export function ownPanel(command: string, agent: SessionAgent): OwnPanel | null {
  const panel = OWN_PANELS.get(command.trim());
  return panel && !LACKS[agent].includes(panel) ? panel : null;
}

/** They do the thing themselves when they are told what to do. The panel of
 *  `/btw` shows in the chat. */
const DOES_IT = /^\/((cd|add-dir|model|effort|autocompact|resume|continue)\s+\S|btw(\s|$))/;

/** How long a command may do nothing visible before it must have opened a
 *  menu. A slow computer needs seconds to show what these ask or did, and the
 *  terminal must not come up in between and go again. */
export function menuAfterMs(command: string): number {
  if (opensPanel(command)) return 0;
  return DOES_IT.test(command.trim()) ? 10_000 : 1500;
}
