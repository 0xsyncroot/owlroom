import {
  useCallback,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type Ref,
} from "react";
import { useTranslation } from "react-i18next";
import {
  readText as clipboardReadText,
  writeText as clipboardWriteText,
} from "@tauri-apps/plugin-clipboard-manager";
import {
  createOutputCursor,
  openClaudeSession,
  resizeClaudeSession,
  sessionOutputChannel,
  writeClaudeSession,
  type SessionFrame,
} from "../../services/tauri/claudeSession";
import { getHotkeyLabel } from "../../hotkeys/display";
import { getHotkeyPlatform, isMacHotkeyPlatform } from "../../hotkeys/platform";
import { useAppStore } from "../../stores/useAppStore";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { focusActiveTerminal, focusChatPrompt } from "../../utils/focusTargets";
import { adjustTerminalFontSize } from "../../utils/fontSettings";
import { getTerminalMinContrast, getTerminalTheme } from "../../utils/theme";
import { selectTerminalViewActive } from "../../stores/slices/terminalSlice";
import {
  AttachmentContextMenu,
  type AttachmentContextMenuItem,
} from "../chat/AttachmentContextMenu";
import {
  createTerminalView,
  getRootZoom,
  terminalFontFamily,
  type TerminalView,
} from "../terminal/createTerminalView";
import { resetInOrder } from "../terminal/resetInOrder";
import { loadTerminalFont } from "../terminal/terminalFont";
import { TerminalEnvOverlay } from "../terminal/TerminalEnvOverlay";
import { TerminalSearchBar } from "../terminal/TerminalSearchBar";
import { toggleTerminalView, waitForWorkspaceEnvironment } from "../terminal/terminalTabActions";
import { trimSelectionTrailingWhitespace } from "../terminal/terminalSelection";
import terminalStyles from "../terminal/TerminalPanel.module.css";
import { LoadingLabel } from "../ui";
import { claudeKeyAction, type ClaudeKeyAction } from "./claudeKeys";
import { holdMembership, takeJoinReply } from "./membership";
import { classifyOpenError } from "./openError";
import { ownViewerId } from "./people";
import { agentName, holderName, useSessionAgent } from "./sessionAgent";
import { inSessionOrder } from "./sessionQueue";
import { shouldSend } from "./terminalReplies";
import { mayTakeFocus } from "./terminalFocus";
import { STARTING_MS, useSettled } from "./useSettled";
import styles from "./ClaudeSession.module.css";

const RESIZE_DELAY_MS = 150;

export interface TerminalSize {
  cols: number;
  rows: number;
}

export interface ClaudeTerminalHandle {
  focus: () => void;
  openSearch: () => void;
  /** Put text into Claude's input without sending it. */
  insert: (text: string) => void;
}

interface ClaudeTerminalProps {
  sessionId: string;
  workspaceId: string;
  isRemote: boolean;
  /** Not covered by a file, a diff, a terminal tab or the history. */
  onScreen: boolean;
  ref?: Ref<ClaudeTerminalHandle>;
  /** How much this window has room for. */
  onRoomChange: (size: TerminalSize) => void;
  /** Claude's screen is up. */
  onReady: () => void;
  /** Its first lines are on the screen. */
  onDrawn: () => void;
  onWriteResult: (delivered: boolean) => void;
}

/** What the effect that owns the terminal shares with the rest. */
interface OpenTerminal extends TerminalView {
  container: HTMLDivElement;
  insert: (text: string) => void;
  fitSoon: () => void;
}

/**
 * The screen of a session's `claude`. Joins the session as it mounts and
 * leaves it as it unmounts, unless the chat takes over; Claude keeps running. One instance is one run:
 * the parent mounts a new one after Claude ended.
 */
export function ClaudeTerminal({
  sessionId,
  workspaceId,
  isRemote,
  onScreen,
  ref,
  onRoomChange,
  onReady,
  onDrawn,
  onWriteResult,
}: ClaudeTerminalProps) {
  const { t } = useTranslation("chat");
  const { t: tCommon } = useTranslation();
  const hostRef = useRef<HTMLDivElement>(null);
  const openRef = useRef<OpenTerminal | null>(null);
  const [view, setView] = useState<TerminalView | null>(null);
  const [starting, setStarting] = useState(true);
  const startTakes = useSettled(starting, STARTING_MS);
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [searchFocus, setSearchFocus] = useState(0);
  const [menu, setMenu] = useState<{ x: number; y: number; hasSelection: boolean } | null>(null);

  const cols = useAppStore((s) => s.claudeSessions[sessionId]?.cols);
  const rows = useAppStore((s) => s.claudeSessions[sessionId]?.rows);
  const fontSize = useAppStore((s) => s.terminalFontSize);
  const uiFontSize = useAppStore((s) => s.uiFontSize);
  const themeId = useAppStore((s) => s.currentThemeId);
  const monoFont = useAppStore((s) => s.fontFamilyMono);
  const keybindings = useAppStore((s) => s.keybindings);

  const openSearch = useCallback(() => {
    setSearchOpen(true);
    setSearchFocus((token) => token + 1);
  }, []);

  const copySelection = useCallback(() => {
    const term = openRef.current?.term;
    if (!term?.hasSelection()) return;
    void clipboardWriteText(trimSelectionTrailingWhitespace(term.getSelection()))
      .then(() => term.clearSelection())
      .catch(() => {});
  }, []);

  const pasteClipboard = useCallback(() => {
    void clipboardReadText()
      .then((text) => {
        if (text) openRef.current?.term.paste(text);
      })
      .catch(() => {});
  }, []);

  const runAction = (action: Exclude<ClaudeKeyAction, { kind: "claude" | "app" | "nothing" }>) => {
    switch (action.kind) {
      case "send":
        openRef.current?.term.input(action.data);
        return;
      case "copy":
        copySelection();
        return;
      case "paste":
        pasteClipboard();
        return;
      case "open-search":
        openSearch();
        return;
      case "zoom":
        adjustTerminalFontSize(action.direction === "in" ? 1 : -1);
        return;
      case "cycle":
        useAppStore.getState().cycleWorkspaceTab(action.direction);
        return;
      case "toggle-panel":
        void toggleTerminalView().then(() =>
          requestAnimationFrame(() => {
            if (selectTerminalViewActive(useAppStore.getState())) focusActiveTerminal();
            else focusChatPrompt();
          }),
        );
        return;
    }
  };

  // The terminal lives longer than a render, so it calls these through refs.
  const live = useRef({ runAction, onRoomChange, onReady, onDrawn, onWriteResult });
  useLayoutEffect(() => {
    live.current = { runAction, onRoomChange, onReady, onDrawn, onWriteResult };
  });

  useImperativeHandle(
    ref,
    () => ({
      focus: () => openRef.current?.term.focus(),
      openSearch,
      insert: (text) => openRef.current?.insert(text),
    }),
    [openSearch],
  );

  useLayoutEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    const platform = getHotkeyPlatform();
    const container = document.createElement("div");
    container.className = styles.screen;
    host.append(container);
    const rootZoom = getRootZoom();
    if (rootZoom !== 1) container.style.zoom = String(1 / rootZoom);

    const keyHandler = (ev: KeyboardEvent): boolean => {
      const action = claudeKeyAction(
        ev,
        useAppStore.getState().keybindings,
        platform,
        terminal.term.hasSelection(),
      );
      if (action.kind === "claude") {
        if (action.keep) ev.stopPropagation();
        return true;
      }
      if (action.kind === "app") return false;
      ev.preventDefault();
      ev.stopImmediatePropagation();
      if (action.kind !== "nothing") live.current.runAction(action);
      return false;
    };
    const terminal = createTerminalView(container, {
      fontSize: useAppStore.getState().terminalFontSize * rootZoom,
      keyHandler,
      onFontMeasured: () => fitSoon(),
    });
    const { term, fit, handleCopy } = terminal;
    // The Windows console redraws its lines itself after a resize.
    if (!isRemote && platform === "windows") term.options.windowsPty = { backend: "conpty" };
    // Everything that wants to put the cursor "in the chat" finds it here.
    term.textarea?.setAttribute("data-chat-input", "");
    term.textarea?.setAttribute("aria-label", t("claude_session_label", { agent: holderName(sessionId) }));

    let disposed = false;
    let joined = false;
    const membership = holdMembership(sessionId);
    let ended = false;
    let replaying = 0;
    let sent: TerminalSize | null = null;
    let fitTimer: ReturnType<typeof setTimeout> | undefined;
    // Until the size of the session is known, frames and keys wait.
    let early: SessionFrame[] | null = [];
    let earlyKeys = "";
    let insertLater = "";
    const nextBytes = createOutputCursor();

    const room = (): TerminalSize | null => {
      if (container.clientWidth === 0 || container.clientHeight === 0) return null;
      const size = fit.proposeDimensions();
      return size && Number.isFinite(size.cols) && Number.isFinite(size.rows)
        ? { cols: size.cols, rows: size.rows }
        : null;
    };

    const reportRoom = () => {
      const size = room();
      if (!size || (sent?.cols === size.cols && sent.rows === size.rows)) return;
      live.current.onRoomChange(size);
      if (!joined || ended) return;
      sent = size;
      resizeClaudeSession(sessionId, size.cols, size.rows).catch((error) => {
        sent = null;
        console.error("Failed to resize the Claude session:", error);
      });
    };
    const fitSoon = () => {
      clearTimeout(fitTimer);
      fitTimer = setTimeout(reportRoom, RESIZE_DELAY_MS);
    };
    const resizeObserver = new ResizeObserver(fitSoon);
    resizeObserver.observe(container);

    const show = (frame: SessionFrame) => {
      if (disposed) return;
      if (early) {
        early.push(frame);
        return;
      }
      if (frame.kind === "exit") {
        ended = true;
        membership.ended();
        term.options.disableStdin = true;
        term.write("\x1b[?25l");
        useAppStore.getState().endClaudeSession(sessionId, { kind: "exited", code: frame.code });
        return;
      }
      if (frame.kind === "snapshot" && frame.reset) resetInOrder(term);
      const bytes = nextBytes(frame);
      if (!bytes || bytes.byteLength === 0) return;
      if (frame.kind === "snapshot") {
        replaying += 1;
        term.write(bytes, () => {
          replaying -= 1;
          // Taken in now, drawn in the next frame.
          requestAnimationFrame(() => requestAnimationFrame(() => live.current.onDrawn()));
        });
      } else {
        term.write(bytes);
      }
      setStarting(false);
    };

    const send = (data: string) => {
      if (ended) return;
      if (early) {
        earlyKeys += data;
        return;
      }
      writeClaudeSession(sessionId, data).then(
        () => live.current.onWriteResult(true),
        (error) => {
          console.error("Failed to type into the Claude session:", error);
          if (!disposed && !ended) live.current.onWriteResult(false);
        },
      );
    };
    const onData = term.onData((data) => {
      const state = useAppStore.getState();
      const session = selectClaudeSession(sessionId)(state);
      const context = {
        replaying: replaying > 0,
        viewerIds: session?.viewers.map((viewer) => viewer.id) ?? [],
        ownId: session ? ownViewerId(state, session) : null,
      };
      if (shouldSend(data, context)) send(data);
    });

    // Claude takes pasted text as one piece once it asked for that. Before,
    // each line of it would be sent as a message of its own.
    const insertNow = () => {
      if (!insertLater || !term.modes.bracketedPasteMode) return;
      const text = insertLater;
      insertLater = "";
      term.paste(text);
    };
    const onWriteParsed = term.onWriteParsed(insertNow);

    const onContextMenu = (ev: MouseEvent) => {
      ev.preventDefault();
      ev.stopPropagation();
      setMenu({ x: ev.clientX, y: ev.clientY, hasSelection: term.hasSelection() });
    };
    container.addEventListener("contextmenu", onContextMenu, { capture: true });

    openRef.current = {
      ...terminal,
      container,
      fitSoon,
      insert: (text) => {
        insertLater += text;
        insertNow();
      },
    };
    setView(terminal);

    const open = async () => {
      await terminal.fontReady;
      if (!isRemote) await waitForWorkspaceEnvironment(workspaceId);
      if (disposed) return;
      const size = room() ?? { cols: term.cols, rows: term.rows };
      term.resize(size.cols, size.rows);
      live.current.onRoomChange(size);
      sent = size;
      const before = useAppStore.getState().claudeSessions[sessionId];
      const reply = await openClaudeSession(
        sessionId,
        size.cols,
        size.rows,
        sessionOutputChannel(show),
      );
      joined = true;
      membership.joined();
      takeJoinReply(sessionId, workspaceId, before, reply);
      if (disposed) return;
      const session = useAppStore.getState().claudeSessions[sessionId] ?? reply.session;
      term.resize(session.cols, session.rows);
      const frames = early ?? [];
      early = null;
      for (const frame of frames) show(frame);
      if (earlyKeys) send(earlyKeys);
      if (reply.reused) setStarting(false);
      live.current.onReady();
      reportRoom();
    };
    inSessionOrder(sessionId, open).catch((error) => {
      if (disposed) return;
      ended = true;
      membership.ended();
      useAppStore.getState().endClaudeSession(sessionId, classifyOpenError(error, isRemote));
    });

    return () => {
      disposed = true;
      clearTimeout(fitTimer);
      resizeObserver.disconnect();
      container.removeEventListener("contextmenu", onContextMenu, { capture: true });
      container.removeEventListener("copy", handleCopy);
      onData.dispose();
      onWriteParsed.dispose();
      openRef.current = null;
      term.dispose();
      container.remove();
      membership.release();
    };
    // `t` only names the terminal, which is no reason to join again.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sessionId, workspaceId, isRemote]);

  // The event about the end can come without the last frame.
  const exited = useAppStore((s) => s.claudeSessionEnds[sessionId]?.kind === "exited");
  useEffect(() => {
    if (exited && openRef.current) openRef.current.term.options.disableStdin = true;
  }, [exited]);

  // Everyone draws at the size the host settled on.
  useEffect(() => {
    if (cols && rows) openRef.current?.term.resize(cols, rows);
  }, [cols, rows]);

  useEffect(() => {
    const open = openRef.current;
    if (!open) return;
    const rootZoom = getRootZoom();
    open.container.style.zoom = rootZoom === 1 ? "" : String(1 / rootZoom);
    open.term.options.fontSize = fontSize * rootZoom;
    open.term.options.fontFamily = terminalFontFamily();
    open.term.options.theme = getTerminalTheme();
    open.term.options.minimumContrastRatio = getTerminalMinContrast();
    void loadTerminalFont(open.term, open.fitSoon);
    open.fitSoon();
  }, [fontSize, uiFontSize, themeId, monoFont]);

  useEffect(() => {
    if (onScreen && mayTakeFocus()) openRef.current?.term.focus();
  }, [onScreen]);

  const agent = agentName(useSessionAgent(sessionId));
  const isMac = isMacHotkeyPlatform();
  const menuItems: AttachmentContextMenuItem[] = [
    ...(menu?.hasSelection
      ? [
          {
            label: tCommon("copy"),
            shortcut: getHotkeyLabel("terminal.copy-selection", keybindings, isMac) ?? undefined,
            onSelect: () => {
              copySelection();
              setMenu(null);
            },
          },
        ]
      : []),
    {
      label: tCommon("terminal_paste"),
      shortcut: getHotkeyLabel("terminal.paste", keybindings, isMac) ?? undefined,
      onSelect: () => {
        pasteClipboard();
        setMenu(null);
        openRef.current?.term.focus();
      },
    },
  ];

  return (
    <div className={`${terminalStyles.termContainer} ${styles.terminal}`}>
      {searchOpen && (
        <TerminalSearchBar
          addon={view?.search ?? null}
          query={searchQuery}
          onQueryChange={setSearchQuery}
          onClose={() => {
            setSearchOpen(false);
            view?.search.clearDecorations();
            view?.term.focus();
          }}
          focusToken={searchFocus}
        />
      )}
      <div ref={hostRef} className={styles.screenHost} />
      {startTakes && (
        <div className={styles.starting}>
          <LoadingLabel label={t("claude_starting", { agent })} />
        </div>
      )}
      {!isRemote && <TerminalEnvOverlay workspaceId={workspaceId} />}
      {menu && (
        <AttachmentContextMenu
          x={menu.x}
          y={menu.y}
          items={menuItems}
          onClose={() => setMenu(null)}
        />
      )}
    </div>
  );
}
