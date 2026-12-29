import {
  useCallback,
  useEffect,
  useId,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type Dispatch,
  type KeyboardEvent,
  type Ref,
  type RefObject,
  type SetStateAction,
} from "react";
import { useTranslation } from "react-i18next";
import { isMacHotkeyPlatform } from "../../hotkeys/platform";
import { agentName, useSessionAgent } from "../claude-session/sessionAgent";
import { useSlashPicker } from "../../hooks/useSlashPicker";
import { listFileNames, type FileEntry, type SlashCommand } from "../../services/tauri";
import { useAppStore } from "../../stores/useAppStore";
import type { TeamMember } from "../../types/claudeTeam";
import { renderComposerHighlightContent } from "../chat/composer/ComposerHighlightOverlay";
import { VoiceButton, VoiceStatus } from "../chat/composer/ComposerVoice";
import { extractMentionQuery } from "../chat/composer/mentionQuery";
import { useComposerAppend } from "../chat/composer/useComposerAppend";
import { useComposerPastedText } from "../chat/composer/useComposerPastedText";
import { useComposerVoice } from "../chat/composer/useComposerVoice";
import { ComposerDocRefStrip, useComposerDocRefs } from "../chat/documents/ComposerDocRefStrip";
import { useDocumentMentionPicker } from "../chat/documents/useDocumentMentionPicker";
import { FileMentionPicker, matchFiles } from "../chat/FileMentionPicker";
import { SlashCommandPicker } from "../chat/SlashCommandPicker";
import { LeadPeople } from "../lead/LeadPeople";
import { isLeadSession } from "../sessions/sessionGroup";
import { Icon } from "../ui";
import { giveBack, openBox } from "./draftBox";
import { pastedFiles } from "./files/chatFiles";
import { ComposerFiles } from "./files/ComposerFiles";
import { useTextMenu } from "./files/TextMenu";
import type { ClaudeFiles } from "./files/useClaudeFiles";
import { matchPeople, PeopleOptions } from "./PeopleOptions";
import { PlusMenu } from "./PlusMenu";
import { openSessionTool } from "../session-tools/sessionTools";
import { opensPanel, ownPanel } from "./sessionView";
import { forPeople } from "./teamTags";
import { holdHeightWhileReplacing, revealCaret, showFullLines } from "./caret";
import { useFreshGuard } from "./useFreshGuard";
import { useSlashCommands } from "./useSlashCommands";
import type { SendToClaude } from "./useClaudeSending";
import styles from "./ClaudeComposer.module.css";

export interface ClaudeComposerHandle {
  focus: () => void;
}

/** What the message box is for right now. */
export type ComposerPurpose =
  | { kind: "message" }
  /** An answer to what Claude asks above. */
  | {
      kind: "answer";
      askId: string;
      placeholder: string;
      sendLabel: string;
      answer: (text: string) => Promise<void>;
    }
  /** Something else comes first. What is written stays. */
  | { kind: "wait"; reason: string };

interface ClaudeComposerProps {
  sessionId: string;
  workspaceId: string;
  isRemote: boolean;
  /** Claude takes messages now. What is written stays until then. */
  ready: boolean;
  purpose: ComposerPurpose;
  working: boolean;
  /** False while something lies over it. */
  onScreen: boolean;
  onSend: SendToClaude;
  /** Show the models to choose from. */
  onModels: () => void;
  onFailed: (error: unknown) => void;
  onStop: () => void;
  /** The own messages of this conversation, for the Up key. */
  sent: string[];
  /** Take the newest message that waits back into the box. False when none
   *  does. */
  onEditWaiting?: () => boolean;
  /** What goes with the next message. */
  files: ClaudeFiles;
  /** Who can be tagged. */
  team: TeamMember[];
  ref?: Ref<ClaudeComposerHandle>;
}

/** The text field with one line, a little more. */
const ONE_ROW_PX = 30;
/** `--line` in the style sheet. */
const LINE_PX = 22;
/** Whether a text field takes the height of its text without a script. */
const sizesItself = () =>
  typeof CSS !== "undefined" && !!CSS.supports?.("field-sizing", "content");
const DRAFT_AFTER_MS = 400;
const NO_MODE = () => {};
const NO_COMMANDS: SlashCommand[] = [];

/** The message box under a conversation with Claude Code. */
export function ClaudeComposer({
  sessionId,
  workspaceId,
  isRemote,
  ready: connected,
  purpose,
  working,
  onScreen,
  onSend,
  onModels,
  onFailed,
  onStop,
  sent,
  onEditWaiting,
  files,
  team,
  ref,
}: ClaudeComposerProps) {
  const { t } = useTranslation("chat");
  const ready = connected && purpose.kind !== "wait";
  const answering = purpose.kind === "answer";
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const [text, setText] = useState(() => useAppStore.getState().chatDrafts[sessionId] ?? "");
  const [cursor, setCursor] = useState(0);
  const [scrolled, setScrolled] = useState(0);
  const repoId = useAppStore((s) => s.workspaces.find((w) => w.id === workspaceId)?.repository_id);
  const projectPath = useAppStore((s) => s.repositories.find((r) => r.id === repoId)?.path);

  useImperativeHandle(
    ref,
    () => ({
      // After the page is drawn: before that it would be laid out just for this.
      focus: () =>
        requestAnimationFrame(() => {
          const textarea = textareaRef.current;
          if (!textarea) return;
          textarea.focus({ preventScroll: true });
          revealCaret(textarea);
        }),
    }),
    [],
  );

  // Drafts outlive this view. The store has them a moment after the last key,
  // for the case that the window goes.
  const draft = useRef(text);
  useEffect(() => {
    draft.current = text;
    const { chatDrafts, setChatDraft } = useAppStore.getState();
    if ((chatDrafts[sessionId] ?? "") === text) return;
    const timer = setTimeout(() => setChatDraft(sessionId, text), DRAFT_AFTER_MS);
    return () => clearTimeout(timer);
  }, [text, sessionId]);
  // Before the box is gone, and before it draws.
  useLayoutEffect(() => {
    const textarea = textareaRef.current;
    const store = useAppStore.getState();
    const before = store.claudePlaces[sessionId]?.selection;
    if (
      textarea &&
      before &&
      (textarea.selectionStart !== before[0] || textarea.selectionEnd !== before[1])
    ) {
      textarea.setSelectionRange(...before);
    }
    const close = openBox(sessionId, setText);
    return () => {
      close();
      store.setChatDraft(sessionId, draft.current);
      if (textarea) {
        const { selectionStart, selectionEnd } = textarea;
        store.updateClaudePlace(sessionId, { selection: [selectionStart, selectionEnd] });
      }
    };
  }, [sessionId]);

  const pasted = useComposerPastedText({
    sessionId,
    composerMode: "prompt",
    chatInput: text,
    setChatInput: setText,
    setCursorPos: setCursor,
    textareaRef,
    onAttachmentPaste: (e) => {
      const pastedOnes = pastedFiles(e.clipboardData);
      if (pastedOnes.length === 0) return;
      e.preventDefault();
      files.addFiles(pastedOnes);
    },
    t,
  });
  const keybindings = useAppStore((s) => s.keybindings);
  const openSettings = useAppStore((s) => s.openSettings);
  const voiceState = useComposerVoice({
    textareaRef,
    cursorPos: cursor,
    setChatInput: setText,
    setCursorPos: setCursor,
    keybindings,
    isMac: isMacHotkeyPlatform(),
    openSettings,
    t,
  });

  const holder = useSessionAgent(sessionId);
  const agent = agentName(holder);
  const commands = useSlashCommands(workspaceId, sessionId, projectPath, holder);
  const docRefs = useComposerDocRefs(sessionId, { text, mode: "prompt", commands: commands.list });
  // An answer is words only. Files stay for the next message.
  const hasContent =
    text.trim() !== "" ||
    (!answering && (files.list.length > 0 || docRefs.count > 0));

  const write = useCallback((next: string, at = next.length) => {
    setText(next);
    setCursor(at);
    requestAnimationFrame(() => {
      const textarea = textareaRef.current;
      if (!textarea) return;
      textarea.setSelectionRange(at, at);
      textarea.focus({ preventScroll: true });
      revealCaret(textarea);
    });
  }, []);

  // Older own messages, with Up and Down as in Claude's terminal.
  const recalled = useRef<{ index: number; draft: string; shown: string } | null>(null);
  const recall = (step: -1 | 1): boolean => {
    const now = recalled.current;
    const index = (now?.index ?? sent.length) + step;
    if (index < 0 || (!now && step > 0)) return false;
    if (index >= sent.length) {
      recalled.current = null;
      write(now?.draft ?? "");
      return true;
    }
    const shown = forPeople(sent[index], team.map(({ name }) => name));
    recalled.current = { index, draft: now?.draft ?? text, shown };
    write(shown);
    return true;
  };
  // Inside a longer text the keys move the caret.
  const goThroughSent = (e: KeyboardEvent<HTMLTextAreaElement>): boolean => {
    const step = e.key === "ArrowUp" ? -1 : e.key === "ArrowDown" ? 1 : 0;
    if (!step || answering || e.ctrlKey || e.metaKey || e.altKey) return false;
    if (e.shiftKey) return recall(step);
    const { selectionStart: from, selectionEnd: to } = e.currentTarget;
    if (from !== to) return false;
    if (recalled.current?.shown === text) return to === text.length && recall(step);
    if (step > 0) return false;
    recalled.current = null;
    if (empty && onEditWaiting?.()) return true;
    return (from === 0 || !tall) && recall(step);
  };

  // Enter that was meant for a message must not answer a new question.
  const guard = useFreshGuard();
  const askId = answering ? purpose.askId : null;
  const { restart } = guard;
  useLayoutEffect(() => {
    if (askId) restart();
  }, [askId, restart]);

  const send = async (typed = text, now = false) => {
    if (!ready || (!typed.trim() && !hasContent)) return;
    if (answering) {
      if (guard.isFresh()) return;
      const answer = pasted.expandAndClear(typed);
      setText("");
      recalled.current = null;
      // The card says why it failed.
      await purpose.answer(answer.trim()).catch(() => giveBack(sessionId, answer));
      return;
    }
    const panel = isRemote ? null : ownPanel(typed);
    // Antigravity doesn't say which skills it has.
    if (panel && !(panel === "skills" && holder === "antigravity")) {
      setText("");
      recalled.current = null;
      if (panel === "model") onModels();
      else openSessionTool(panel, { sessionId, workspaceId });
      return;
    }
    const message = docRefs.consume(pasted.expandAndClear(typed));
    voiceState.voice.cancel();
    setText("");
    recalled.current = null;
    const taken = files.take();
    try {
      await (now ? onSend(message, taken, true) : onSend(message, taken));
    } catch (error) {
      console.error("[claude-chat] Failed to send:", error);
      // Give it back, in front of what was written meanwhile.
      giveBack(sessionId, docRefs.restore(message), error);
      files.giveBack(taken);
      onFailed(error);
    }
  };

  // Text other parts of the app put into the message box.
  const prefill = useAppStore((s) => s.chatInputPrefill);
  const { restore } = docRefs;
  const clearPasted = pasted.clear;
  useEffect(() => {
    if (!prefill || !onScreen) return;
    useAppStore.getState().setChatInputPrefill(null);
    clearPasted();
    write(restore(prefill));
  }, [prefill, onScreen, clearPasted, restore, write]);
  useComposerAppend(setText, NO_MODE, textareaRef);

  const slash = useSlashPicker({
    chatInput: text,
    composerMode: "prompt",
    slashCommands: purpose.kind === "message" ? commands.list : NO_COMMANDS,
    sign: holder === "codex" ? "$" : "/",
    onOpen: purpose.kind === "message" ? commands.reload : undefined,
    onSelectCommand: (command, line) => {
      pasted.clear();
      if (!ready) {
        write(line);
        return;
      }
      void send(line);
      commands.used(command);
    },
    onAutocomplete: (line) => write(line),
  });
  const mentions = useMentions({
    team,
    workspaceId,
    sessionId,
    isRemote,
    text,
    cursor,
    write,
    textareaRef,
    setText,
    setCursor,
  });

  const handleKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Escape" && voiceState.voice.state === "recording") {
      e.preventDefault();
      voiceState.voice.cancel();
      return;
    }
    if (pasted.handleKeyDown(e)) return;
    if (mentions.handleKeyDown(e) || slash.handleKeyDown(e)) {
      e.preventDefault();
      return;
    }
    if (e.key === "Enter" && !e.shiftKey && !e.altKey) {
      e.preventDefault();
      void send(text, isMacHotkeyPlatform() ? e.metaKey : e.ctrlKey);
      return;
    }
    if (e.key === "Backspace" && !e.repeat && text === "" && files.list.length > 0) {
      e.preventDefault();
      files.remove(files.list[files.list.length - 1].id);
      return;
    }
    if (goThroughSent(e)) e.preventDefault();
  };

  // Ctrl+U, Cmd+U on a Mac, wherever the focus is in this session's view.
  const { pick } = files;
  useEffect(() => {
    if (!onScreen) return;
    const onKey = (e: globalThis.KeyboardEvent) => {
      const mod = isMacHotkeyPlatform() ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
      if (!mod || e.shiftKey || e.altKey || e.defaultPrevented || e.key.toLowerCase() !== "u") return;
      const field = document.activeElement;
      const elsewhere = field instanceof HTMLElement && field.closest("input, textarea, [contenteditable]");
      if (document.querySelector('[role="dialog"]') || (elsewhere && field !== textareaRef.current)) return;
      e.preventDefault();
      pick();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onScreen, pick]);

  // One row until there is more. Back to one only when all is gone, so that
  // nothing jumps while a person types.
  const [tall, setTall] = useState(false);
  // Its first message says who can help.
  const isLead = useAppStore((s) => isLeadSession(s, workspaceId, sessionId));
  const beginsLead = isLead && !isRemote && sent.length === 0 && !working && purpose.kind === "message";

  const empty = text === "" && files.list.length === 0;
  if (tall && empty) setTall(false);
  else if (!tall && (files.list.length > 0 || text.includes("\n"))) setTall(true);

  // What stands above the text takes nothing from its lines, see the style sheet.
  const boxRef = useRef<HTMLDivElement>(null);
  const aboveRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const textarea = textareaRef.current;
    const above = aboveRef.current;
    if (!textarea || !above) return;
    const observer = new ResizeObserver(() => {
      boxRef.current?.style.setProperty("--above", `${above.offsetHeight}px`);
      if (textarea.value && textarea.offsetHeight > ONE_ROW_PX) setTall(true);
      revealCaret(textarea);
    });
    observer.observe(textarea);
    observer.observe(above);
    const stopHolding = holdHeightWhileReplacing(textarea);
    return () => {
      observer.disconnect();
      stopHolding();
    };
  }, []);
  const lineFrame = useRef(0);
  useEffect(() => () => cancelAnimationFrame(lineFrame.current), []);
  const cursorMoved = () => {
    cancelAnimationFrame(lineFrame.current);
    lineFrame.current = requestAnimationFrame(
      () => textareaRef.current && showFullLines(textareaRef.current, LINE_PX),
    );
  };
  // Text that something else than a key put there.
  const typedText = useRef(text);
  useEffect(() => {
    if (typedText.current === text) return;
    typedText.current = text;
    const frame = requestAnimationFrame(() => textareaRef.current && revealCaret(textareaRef.current));
    return () => cancelAnimationFrame(frame);
  }, [text]);

  // The style sheet makes the box as high as its text, where the engine can.
  // Else by hand. Reading the height lays out the whole page.
  useLayoutEffect(() => {
    const textarea = textareaRef.current;
    if (!textarea || sizesItself()) return;
    if (!textarea.style.height && !text) return;
    textarea.style.height = "";
    if (!text) return;
    const height = textarea.scrollHeight;
    textarea.style.height = `${height}px`;
    if (height > ONE_ROW_PX) setTall(true);
  }, [text, tall]);

  const slashId = useId();
  const textMenu = useTextMenu();
  const removeFile = (id: string) => {
    files.remove(id);
    // Its button is gone, and with it the focus.
    textareaRef.current?.focus();
  };
  const stops = working && !hasContent;
  const sendLabel = answering ? purpose.sendLabel : t("send_message");
  const placeholder =
    purpose.kind === "message"
      ? working
        ? t("claude_chat_placeholder_working", { keys: isMacHotkeyPlatform() ? "⌘+Enter" : "Ctrl+Enter" })
        : t("claude_chat_placeholder", { agent })
      : answering
        ? purpose.placeholder
        : purpose.reason;
  return (
    <div ref={boxRef} className={styles.box} data-files={files.list.length > 0 || undefined}>
      {mentions.picker}
      {slash.showSlashPicker && (
        <SlashCommandPicker
          id={slashId}
          commands={slash.slashResults}
          query={slash.slashToken}
          opensTerminal={(command) =>
            holder === "claude" &&
            (isRemote || !ownPanel(`/${command.name}`)) &&
            (command.terminal ?? opensPanel(`/${command.name}`))
          }
          selectedIndex={slash.selectedIndex}
          onSelect={slash.selectCommand}
          onHover={slash.setSelectedIndex}
        />
      )}
      <div ref={aboveRef}>
        {/* The placeholder is gone once there is text, and it matters most then. */}
        {purpose.kind !== "message" && text.trim() !== "" && (
          <div className={styles.purpose} role="status">
            {answering ? purpose.sendLabel : purpose.reason}
          </div>
        )}
        {beginsLead && (
          <LeadPeople
            workspaceId={workspaceId}
            team={team}
            text={text}
            setText={setText}
            textareaRef={textareaRef}
          />
        )}
        <ComposerDocRefStrip sessionId={sessionId} heldBack={docRefs.heldBack} />
        <ComposerFiles files={files.list} notAdded={files.notAdded} onRemove={removeFile} />
      </div>
      <div className={styles.bar} data-tall={tall || undefined}>
        <PlusMenu
          sessionId={sessionId}
          workspaceId={workspaceId}
          isRemote={isRemote}
          onPickFiles={files.pick}
          onSlash={purpose.kind === "message" && !text.trim() ? () => write("/") : null}
        />
        <div
          className={styles.textWrap}
          onMouseDown={(e) => {
            if (e.target !== e.currentTarget) return;
            e.preventDefault();
            textareaRef.current?.focus();
          }}
        >
          {pasted.hasActiveTokens && (
            <div className={styles.highlight} aria-hidden="true">
              <div style={{ transform: `translateY(-${scrolled}px)` }}>
                {renderComposerHighlightContent(text, {
                  pastedBlocks: pasted.blocks,
                  ultrathinkStyles: { ultrathinkChar: "", ultrathinkCharAnimated: "" },
                })}
              </div>
            </div>
          )}
          <textarea
            ref={textareaRef}
            // How the app's shortcuts find the message box.
            data-chat-input
            rows={1}
            className={styles.input}
            data-highlight={pasted.hasActiveTokens || undefined}
            value={text}
            placeholder={placeholder}
            aria-label={t("claude_chat_placeholder", { agent })}
            onChange={(e) => {
              typedText.current = e.target.value;
              setText(e.target.value);
              setCursor(e.target.selectionStart);
              cursorMoved();
            }}
            onSelect={(e) => {
              setCursor(e.currentTarget.selectionStart);
              cursorMoved();
            }}
            onScroll={(e) => setScrolled(e.currentTarget.scrollTop)}
            onKeyDown={handleKeyDown}
            onPaste={pasted.handlePaste}
            onContextMenu={textMenu.onContextMenu}
            aria-controls={slash.showSlashPicker ? slashId : undefined}
            aria-activedescendant={
              slash.showSlashPicker ? `${slashId}-${slash.selectedIndex}` : undefined
            }
          />
        </div>
        <VoiceStatus voiceState={voiceState} openVoiceSettings={() => openSettings("plugins")} />
        <div className={styles.voice} data-idle={voiceState.voice.state === "idle" || undefined}>
          <VoiceButton voiceState={voiceState} disabled={!ready} />
        </div>
        <button
          type="button"
          className={styles.send}
          data-stop={stops || undefined}
          disabled={!ready || (!stops && !hasContent)}
          aria-label={stops ? t("claude_chat_stop_turn") : sendLabel}
          title={
            stops
              ? `${t("claude_chat_stop_turn")} (Esc)`
              : purpose.kind === "wait"
                ? purpose.reason
                : `${sendLabel} (Enter)`
          }
          onClick={() => (stops ? onStop() : void send())}
        >
          {stops ? <span className={styles.stop} /> : <Icon name="send" />}
        </button>
      </div>
      {textMenu.menu}
    </div>
  );
}

interface MentionsOptions {
  team: TeamMember[];
  workspaceId: string;
  sessionId: string;
  isRemote: boolean;
  text: string;
  cursor: number;
  write: (text: string, at?: number) => void;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  setText: Dispatch<SetStateAction<string>>;
  setCursor: Dispatch<SetStateAction<number>>;
}

/** The list behind "@": people, files of the workspace, then documents. */
function useMentions({
  team,
  workspaceId,
  sessionId,
  isRemote,
  text,
  cursor,
  write,
  textareaRef,
  setText,
  setCursor,
}: MentionsOptions) {
  const [files, setFiles] = useState<FileEntry[] | null>(null);
  const query = extractMentionQuery(text, cursor);
  const [picked, setPicked] = useState({ query, index: 0, dismissed: false });
  if (picked.query !== query) setPicked({ query, index: 0, dismissed: false });

  const wanted = query !== null;
  useEffect(() => {
    if (!wanted || files) return;
    let cancelled = false;
    listFileNames(workspaceId)
      .then((found) => !cancelled && setFiles(found))
      .catch((error) => console.error("Failed to load workspace files:", error));
    return () => {
      cancelled = true;
    };
  }, [wanted, files, workspaceId]);

  const results = useMemo(
    () => (query === null || !files ? [] : matchFiles(files, query)),
    [files, query],
  );
  const documents = useDocumentMentionPicker({
    sessionId,
    mentionQuery: query,
    isRemote,
    chatInput: text,
    cursorPos: cursor,
    setChatInput: setText,
    setCursorPos: setCursor,
    textareaRef,
  });
  const people = useMemo(() => matchPeople(team, sessionId, query), [team, sessionId, query]);
  const count = people.length + results.length + documents.count;
  const open = wanted && count > 0 && !picked.dismissed;

  const insert = (mention: string) => {
    const at = text.slice(0, cursor).lastIndexOf("@");
    write(text.slice(0, at) + mention + text.slice(cursor), at + mention.length);
  };
  // A folder stays open for the next part of the path.
  const insertFile = (file: FileEntry) => insert(`@${file.path}${file.is_directory ? "" : " "}`);
  const insertPerson = (person: TeamMember) => insert(`@${person.name} `);
  const setIndex = (index: number) => setPicked((now) => ({ ...now, index }));

  /** True when the list took the key. */
  const handleKeyDown = (e: KeyboardEvent): boolean => {
    if (!open) return false;
    switch (e.key) {
      case "ArrowDown":
        setIndex(Math.min(picked.index + 1, count - 1));
        return true;
      case "ArrowUp":
        setIndex(Math.max(picked.index - 1, 0));
        return true;
      case "Escape":
        setPicked((now) => ({ ...now, dismissed: true }));
        return true;
      case "Tab":
      case "Enter": {
        if (e.shiftKey) return false;
        const person = people[picked.index];
        const result = results[picked.index - people.length];
        if (person) insertPerson(person);
        else if (result) insertFile(result.file);
        else documents.selectAt(picked.index - people.length - results.length);
        return true;
      }
      default:
        return false;
    }
  };

  return {
    handleKeyDown,
    picker: open && (
      <FileMentionPicker
        results={results}
        selectedIndex={picked.index}
        onSelect={insertFile}
        onHover={setIndex}
        leading={{
          count: people.length,
          options: (
            <PeopleOptions
              people={people}
              selectedIndex={picked.index}
              dividerAfter={people.length > 0 && count > people.length}
              onSelect={insertPerson}
              onHover={setIndex}
            />
          ),
        }}
        extraOptions={documents.renderOptions(
          people.length + results.length,
          picked.index,
          setIndex,
        )}
      />
    ),
  };
}
