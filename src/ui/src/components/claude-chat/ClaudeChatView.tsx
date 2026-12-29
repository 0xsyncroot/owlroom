import { useEffect, useRef, useState, type ReactNode } from "react";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../stores/useAppStore";
import { backHint } from "../claude-session/ClaudeSessionEndCard";
import { claudeNeedsYou, claudeStatusLabel } from "../claude-session/claudeStatus";
import { agentName, useSessionAgent } from "../claude-session/sessionAgent";
import { mayTakeFocus } from "../claude-session/terminalFocus";
import { useSettled } from "../claude-session/useSettled";
import { useTranslation } from "react-i18next";
import { AskCard } from "./AskCard";
import type { ClaudeChatEntry } from "../../types/claudeChat";
import type { ShownChat } from "./chatState";
import { BackgroundLine } from "./BackgroundLine";
import { ClaudeChat } from "./ClaudeChat";
import { ClaudeComposer, type ClaudeComposerHandle, type ComposerPurpose } from "./ClaudeComposer";
import { ComposerFooter } from "./ComposerFooter";
import type { FooterMenuHandle } from "./FooterMenu";
import { DockNote } from "./DockNote";
import { DropPlace } from "./files/DropPlace";
import { PictureNames } from "./files/PictureNames";
import { Pictures } from "./files/Pictures";
import { useClaudeFiles } from "./files/useClaudeFiles";
import { useMessageMenu } from "./MessageMenu";
import type { OnItsWay } from "./pendingPrompts";
import { PeopleProvider, usePeopleOf } from "./People";
import { lastWaiting, takeBack } from "./takeBack";
import { useTeam } from "../human-team/useTeam";
import { SideCard } from "./SideCard";
import { SwitchCard } from "./SwitchCards";
import { useAsk } from "./useAsk";
import { useDockCard } from "./useDockCard";
import type { SendToClaude } from "./useClaudeSending";
import styles from "./ClaudeChat.module.css";

/** The question reaches the chat a moment after the session says it waits. */
const ASK_DELAY_MS = 700;

interface ClaudeChatViewProps {
  sessionId: string;
  workspaceId: string;
  isRemote: boolean;
  chat: ShownChat;
  /** It is what the person looks at. */
  onScreen: boolean;
  /** Still seen while the terminal gets ready: it keeps its looks. */
  leaving?: boolean;
  /** Claude's process is there and takes input. */
  ready: boolean;
  working: boolean;
  /** Claude's process is over. */
  ended?: boolean;
  onReload: () => void;
  onSend: SendToClaude;
  onSendFailed: (error: unknown) => void;
  onStop: () => void;
  onOpenTerminal: () => void;
  /** The card that says how Claude ended, once it did. */
  endNote?: ReactNode;
  /** The session goes to another agent, which is on its way. */
  handingOver?: boolean;
  /** The one that had it is not gone yet. What it asks is over. */
  oldEnds?: boolean;
  /** Above the message box, like that Claude starts. */
  children?: ReactNode;
}

/** What this person sent, to get it back into the message box. */
function useSent(entries: ClaudeChatEntry[]): string[] {
  const [known, setKnown] = useState<{ entries: ClaudeChatEntry[]; sent: string[] }>({ entries: [], sent: [] });
  if (known.entries === entries) return known.sent;
  let sent = entries.flatMap((e) =>
    e.kind === "prompt" && !e.sender && !e.unknown_sender && e.text ? [e.text] : [],
  );
  if (sent.length === known.sent.length && sent.every((words, i) => words === known.sent[i])) {
    sent = known.sent;
  }
  setKnown({ entries, sent });
  return sent;
}

/** A session as a chat: the conversation, what Claude asks, the message box. */
export function ClaudeChatView({
  sessionId,
  workspaceId,
  isRemote,
  chat,
  onScreen,
  leaving = false,
  ready,
  working,
  ended = false,
  onReload,
  onSend,
  onSendFailed,
  onStop,
  onOpenTerminal,
  endNote = null,
  handingOver = false,
  oldEnds = false,
  children,
}: ClaudeChatViewProps) {
  const { t } = useTranslation("chat");
  const session = useAppStore(selectClaudeSession(sessionId));
  const holder = useSessionAgent(sessionId);
  const asks = !oldEnds && !!session && claudeNeedsYou(session.waiting);
  const askHidden = useSettled(asks && !chat.ask, ASK_DELAY_MS);
  // Only Claude's questions come here. One can still be in the last page of the
  // conversation after another agent took over.
  const open = useAsk(sessionId, oldEnds || holder !== "claude" ? null : chat.ask);
  const agent = agentName(holder);
  const card = useDockCard({
    sessionId,
    isRemote,
    chat,
    asks: ready && (!!open || asks),
    ended: endNote !== null,
    started: ready && chat.started && !handingOver,
    working,
  });
  // One card at a time, see `dockCards.ts`.
  const showsAsk = card === null || card.kind === "question";
  const files = useClaudeFiles(sessionId, onScreen);
  const viewRef = useRef<HTMLDivElement>(null);
  const composerRef = useRef<ClaudeComposerHandle>(null);
  const modelMenu = useRef<FooterMenuHandle>(null);
  const sent = useSent(chat.entries);
  const team = useTeam(session?.connectionId ?? null);
  const people = usePeopleOf(team, chat.entries);
  const messageMenu = useMessageMenu(sessionId, workspaceId, chat.entries, people, !isRemote);

  // While Claude asks something, a message would land in its answer.
  const purpose: ComposerPurpose = open
    ? open.ask.kind === "confirm"
      ? { kind: "wait", reason: t("claude_ask_allow_first") }
      : {
          kind: "answer",
          askId: `${open.ask.id}:${open.step}`,
          answer: open.answerInWords,
          ...(open.ask.kind === "plan"
            ? { placeholder: t("claude_ask_change_here"), sendLabel: t("claude_ask_sends_change") }
            : { placeholder: t("claude_ask_answer_here"), sendLabel: t("claude_ask_sends_answer") }),
        }
    : ended
      ? { kind: "wait", reason: holder === "claude" || isRemote ? t("claude_ended_hint") : backHint(t) }
      : asks
      ? { kind: "wait", reason: t("claude_ask_terminal_first", { agent }) }
      : { kind: "message" };

  const onTakeBack = async (message: OnItsWay, edit: boolean) => {
    const names = team.map(({ name }) => name);
    if ((await takeBack(sessionId, message, edit, names)) && edit) composerRef.current?.focus();
  };

  // The keyboard goes to the message box when the chat shows, and comes back
  // to it from an answered question. An open question takes it itself.
  const askId = open?.ask.id ?? null;
  const wasOnScreen = useRef(false);
  useEffect(() => {
    const opened = onScreen && !wasOnScreen.current;
    wasOnScreen.current = onScreen;
    if (!onScreen || askId) return;
    if (opened ? mayTakeFocus() : document.activeElement === document.body) composerRef.current?.focus();
  }, [onScreen, askId]);

  return (
    <PeopleProvider people={people}>
      <Pictures>
        <PictureNames sessionId={sessionId} entries={chat.entries}>
          <div ref={viewRef} className={styles.view} onContextMenu={messageMenu.onContextMenu}>
            <DropPlace target={viewRef} active={onScreen} onPaths={files.addPaths} onFiles={files.addFiles} />
            <ClaudeChat sessionId={sessionId} workspaceId={workspaceId} chat={chat} onReload={onReload} onSendNow={ready && !open ? onStop : null} onTakeBack={ready ? onTakeBack : null} asks={!!open} onOpenTerminal={onOpenTerminal}>
              {children}
              {card?.kind === "end" && endNote}
              {ready && card?.kind === "side" && chat.side && (
                <SideCard
                  key={chat.side.id}
                  sessionId={sessionId}
                  side={chat.side}
                  onOpenTerminal={onOpenTerminal}
                  onDone={() => composerRef.current?.focus()}
                />
              )}
              {ready && open && showsAsk && <AskCard open={open} onScreen={onScreen} />}
              {ready && askHidden && showsAsk && session && (
                <DockNote
                  title={t("claude_ask_in_terminal", { agent })}
                  detail={
                    session.waiting?.reason === "question"
                      ? session.waiting.detail
                      : claudeStatusLabel(t, session)
                  }
                  action={t("claude_ask_open_terminal")}
                  onAction={onOpenTerminal}
                />
              )}
              {(card?.kind === "confirm" || card?.kind === "limit" || card?.kind === "back") && (
                <SwitchCard
                  sessionId={sessionId}
                  card={card}
                  asks={asks}
                  working={working}
                  onScreen={onScreen}
                  onDone={() => composerRef.current?.focus()}
                />
              )}
              {ready && (onScreen || leaving) && !working && !open && (
                <BackgroundLine sessionId={sessionId} workspaceId={workspaceId} />
              )}
              {(onScreen || leaving) && (
                <ClaudeComposer
                  ref={composerRef}
                  sessionId={sessionId}
                  workspaceId={workspaceId}
                  isRemote={isRemote}
                  ready={ready}
                  purpose={purpose}
                  working={working}
                  onScreen={onScreen}
                  onSend={onSend}
                  onModels={() => modelMenu.current?.open()}
                  onFailed={onSendFailed}
                  onStop={onStop}
                  sent={sent}
                  onEditWaiting={() => {
                    const waiting = ready && !open ? lastWaiting(sessionId) : null;
                    if (waiting) void onTakeBack(waiting, true);
                    return waiting !== null;
                  }}
                  files={files}
                  team={team}
                />
              )}
              <ComposerFooter
                sessionId={sessionId}
                workspaceId={workspaceId}
                model={chat.model}
                effort={chat.effort}
                modelMenu={modelMenu}
              />
            </ClaudeChat>
            {messageMenu.menu}
          </div>
        </PictureNames>
      </Pictures>
    </PeopleProvider>
  );
}
