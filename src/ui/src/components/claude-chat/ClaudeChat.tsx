import {
  useCallback,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ClipboardEvent,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { useTranslation } from "react-i18next";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../stores/useAppStore";
import { LOCAL_VIEWER } from "../../types/claudeSession";
import { isLeadSession } from "../sessions/sessionGroup";
import { Button, Icon, LoadingLabel, Mascot, WorkingSign } from "../ui";
import { claudeNeedsYou, claudeStatusState } from "../claude-session/claudeStatus";
import { anyPersonLabel, ownViewerId, personLabel } from "../claude-session/people";
import { useClaudePlace } from "../activity/useClaudePlace";
import { useSessionAgent } from "../claude-session/sessionAgent";
import { useSettled } from "../claude-session/useSettled";
import { useWorkspaceFileOpener } from "../chat/useWorkspaceFileOpener";
import type { ShownChat } from "./chatState";
import { ChatSurfaceContext, type ChatSurface } from "./chatSurface";
import { conversationText } from "./conversationText";
import { namesOf, usePeople } from "./People";
import { loadOlderEntries } from "./followClaudeChat";
import { tasksOf } from "./now";
import { RightNow } from "./RightNow";
import { onTheWay, type OnItsWay } from "./pendingPrompts";
import { mayTakeBack } from "./takeBack";
import { LiveText, Turn, WaitingMessage } from "./Turn";
import { agentsOfTurns, turnGrouper } from "./turns";
import { useChatScroll, type PlaceKeeper } from "./useChatScroll";
import { TURN_SPACE, useNearTurns } from "./useNearTurns";
import styles from "./ClaudeChat.module.css";

const LOADING_AFTER_MS = 300;

interface ClaudeChatProps {
  sessionId: string;
  workspaceId: string;
  chat: ShownChat;
  onReload: () => void;
  /** Has Claude take what waits at once. Null while it can't. */
  onSendNow?: (() => void) | null;
  /** Takes a message out of Claude's queue, with `edit` into the box. */
  onTakeBack?: ((message: OnItsWay, edit: boolean) => Promise<unknown>) | null;
  /** The message box takes an answer now, so nothing can be edited in it. */
  asks?: boolean;
  onOpenTerminal?: () => void;
  /** Stays at the bottom, in the same column: the message box, a question. */
  children: ReactNode;
}

const NO_PENDING: never[] = [];

/** A session as a conversation. Shows what Claude reports, nothing else. */
export function ClaudeChat({ sessionId, workspaceId, chat, onReload, onSendNow = null, onTakeBack = null, asks = false, onOpenTerminal, children }: ClaudeChatProps) {
  const { t } = useTranslation(["chat", "common"]);
  const session = useAppStore(selectClaudeSession(sessionId));
  const pending = useAppStore((s) => s.claudePendingPrompts[sessionId] ?? NO_PENDING);
  const isLead = useAppStore((s) => isLeadSession(s, workspaceId, sessionId));
  const { entries, live, status, hasMore, queued, coming } = chat;
  const ownId = useAppStore((s) => {
    const entry = selectClaudeSession(sessionId)(s);
    return entry ? ownViewerId(s, entry) : null;
  });
  const waiting = useMemo(() => onTheWay(pending, queued, coming, ownId), [pending, queued, coming, ownId]);
  const together =
    !!session &&
    (session.connectionId !== null ||
      session.viewers.length > 1 ||
      waiting.some((m) => !m.own && !!m.sender));
  // One press is for all of them.
  const lastInQueue = waiting.findLastIndex((m) => m.inQueue && m.from === null);
  const [group] = useState(turnGrouper);
  const turns = useMemo(() => group(entries), [group, entries]);
  const holder = useSessionAgent(sessionId);
  const doneBy = useMemo(() => agentsOfTurns(turns, holder, hasMore), [turns, holder, hasMore]);
  const working =
    !!session && claudeStatusState(session) === "running" && !chat.ask && !claudeNeedsYou(session.waiting);
  const tasks = useMemo(() => (working ? tasksOf(turns) : null), [working, turns]);

  const [older, setOlder] = useState<"idle" | "loading" | "failed">("idle");
  const loadOlder = useCallback(async () => {
    setOlder("loading");
    try {
      await loadOlderEntries(sessionId);
      setOlder("idle");
    } catch (error) {
      console.error("Failed to load older entries:", error);
      setOlder("failed");
    }
  }, [sessionId]);

  const [keeper] = useState<PlaceKeeper>(() => ({
    before: useAppStore.getState().claudePlaces[sessionId],
    keep: (turn, last) => useAppStore.getState().updateClaudePlace(sessionId, { turn, newest: last }),
  }));
  const newest = `${entries.at(-1)?.id}:${waiting.length}:${live?.message_id ?? ""}`;
  const askedEntry = useAppStore((s) =>
    s.claudePlaceAsked?.sessionId === sessionId ? s.claudePlaceAsked.entryId : null,
  );
  const askedTurn = useMemo(
    () =>
      (askedEntry && turns.find((turn) => turn.entries.some((e) => e.id === askedEntry))?.id) || null,
    [askedEntry, turns],
  );
  const near = useNearTurns(turns, keeper.before?.turn?.id ?? null, askedTurn);
  const { scrollerRef, columnRef, away, handleScroll, toEnd, hold } = useChatScroll(
    newest,
    () => {
      if (hasMore && older === "idle") void loadOlder();
    },
    keeper,
    near,
  );
  useClaudePlace({ sessionId, chat, turns, scrollerRef, columnRef, hold, toEnd });

  // Who sends a message wants to see it and what comes of it.
  const sent = useRef(pending);
  useLayoutEffect(() => {
    const before = sent.current;
    sent.current = pending;
    if (pending.length > 0 && pending.length >= before.length && pending.at(-1)?.id !== before.at(-1)?.id) {
      toEnd();
    }
  }, [pending, toEnd]);

  const { openFile, resolveFilePath } = useWorkspaceFileOpener(workspaceId);
  const worktreePath = useAppStore(
    (s) => s.workspaces.find((w) => w.id === workspaceId)?.worktree_path ?? null,
  );
  const nameOf = useNameOf(sessionId);
  const people = usePeople();
  const surface = useMemo<ChatSurface>(
    () => ({ sessionId, worktreePath, hold, openFile, resolveFilePath, nameOf }),
    [sessionId, worktreePath, hold, openFile, resolveFilePath, nameOf],
  );

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const scroller = scrollerRef.current;
    if (!scroller || e.defaultPrevented) return;
    const inField = e.target instanceof Element && e.target.closest("textarea, input");
    if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "a" && !inField) {
      // The conversation, not the whole window.
      e.preventDefault();
      // By the element around it, whose only child stays while turns come and go.
      const all = columnRef.current?.parentElement;
      if (all) getSelection()?.selectAllChildren(all);
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    // In a text field, Home and End belong to its text.
    if (e.key !== "PageUp" && e.key !== "PageDown") return;
    if (e.target === scroller) return;
    e.preventDefault();
    scroller.scrollTop += (e.key === "PageUp" ? -0.9 : 0.9) * scroller.clientHeight;
  };

  /** All of the conversation is selected, but not all of it is drawn. */
  const handleCopy = (e: ClipboardEvent<HTMLDivElement>) => {
    const column = columnRef.current;
    if (!column?.querySelector(TURN_SPACE) || !getSelection()?.containsNode(column)) return;
    e.preventDefault();
    e.clipboardData.setData("text/plain", conversationText(turns, namesOf(people)));
  };

  return (
    <ChatSurfaceContext.Provider value={surface}>
      <div
        ref={scrollerRef}
        className={styles.scroller}
        tabIndex={0}
        role="log"
        aria-label={t("claude_chat_label")}
        aria-live="off"
        onScroll={handleScroll}
        onKeyDown={handleKeyDown}
        onCopy={handleCopy}
      >
        <div className={styles.content}>
          <div className={styles.older}>
            {older === "loading" && <LoadingLabel />}
            {older === "failed" && (
              <Trouble text={t("claude_chat_older_failed")} onRetry={() => void loadOlder()} />
            )}
          </div>
          <div>
            <div ref={columnRef} className={styles.column}>
              {near.parts.map((part) =>
                part.kind === "item" ? (
                  <Turn
                    key={turns[part.index].id}
                    turn={turns[part.index]}
                    live={working && part.index === turns.length - 1}
                    writing={!!live && part.index === turns.length - 1}
                    tasksBelow={tasks?.id}
                    by={doneBy[part.index]}
                  />
                ) : (
                  <div
                    key={`space:${part.at}`}
                    data-turn-space
                    aria-hidden
                    style={{ height: part.height }}
                  />
                ),
              )}
              {live && <LiveText key={live.message_id} sessionId={sessionId} />}
              {waiting.map((message, i) => (
                <WaitingMessage
                  key={i}
                  message={
                    message.held === "question" && chat.side?.open ? { ...message, held: "side" } : message
                  }
                  together={together}
                  onSendNow={i === lastInQueue && working ? onSendNow : null}
                  onTakeBack={
                    // Claude's own queue can't be reached behind a question.
                    onTakeBack && !(asks && message.inQueue) && mayTakeBack(message, session?.connectionId === null)
                      ? (edit) => onTakeBack(message, edit)
                      : null
                  }
                  mayEdit={!asks}
                  onOpenTerminal={onOpenTerminal}
                />
              ))}
              <RightNow
                sessionId={sessionId}
                turn={turns.at(-1)}
                tasks={tasks}
                working={working}
                writing={!!live}
              />
            </div>
          </div>
          {status === "loading" && entries.length === 0 && (
            <LateLoading />
          )}
          {status === "failed" && (
            <div className={entries.length === 0 ? styles.middle : styles.trouble}>
              <Trouble text={t("claude_chat_load_failed")} onRetry={onReload} />
            </div>
          )}
          {status === "ready" && entries.length === 0 && waiting.length === 0 && !working && (
            <div className={styles.middle}>
              <Mascot pose="idle" size={64} />
              <p>{t(isLead ? "claude_chat_empty_lead" : "claude_chat_empty")}</p>
            </div>
          )}
          <div className={styles.dock}>
            {away !== "no" && (
              <button
                type="button"
                className={styles.toEnd}
                aria-label={t("claude_chat_to_end")}
                title={t("claude_chat_to_end")}
                onClick={toEnd}
              >
                {working ? <WorkingSign /> : <Icon name="chevron-down" />}
                {away === "new" && !working && <span>{t("claude_chat_new")}</span>}
              </button>
            )}
            {children}
          </div>
        </div>
      </div>
    </ChatSurfaceContext.Provider>
  );
}

/** A conversation is there sooner as a rule: a sign for that would only blink. */
function LateLoading() {
  const late = useSettled(true, LOADING_AFTER_MS);
  return late ? (
    <div className={styles.middle}>
      <LoadingLabel />
    </div>
  ) : null;
}

function Trouble({ text, onRetry }: { text: string; onRetry: () => void }) {
  const { t } = useTranslation("common");
  return (
    <div className={styles.failed} role="alert">
      <span>{text}</span>
      <Button size="sm" onClick={onRetry}>
        {t("retry")}
      </Button>
    </div>
  );
}

/** Who sent a message: null for this person. */
function useNameOf(sessionId: string): ChatSurface["nameOf"] {
  const { t } = useTranslation("chat");
  const connectionId = useAppStore(
    (s) => selectClaudeSession(sessionId)(s)?.connectionId ?? null,
  );
  const ownName = useAppStore((s) => s.coworkIdentity?.name || s.coworkIdentity?.machine_name);
  const ownRole = useAppStore((s) => s.coworkIdentity?.role ?? "");
  // The host may call this person otherwise, or somebody else had the name.
  const nameThere = useAppStore((s) => {
    const session = selectClaudeSession(sessionId)(s);
    const ownId = session && ownViewerId(s, session);
    const me = ownId && session.viewers.find((viewer) => viewer.id === ownId);
    return me ? personLabel(me) : null;
  });
  const hostLabel = useAppStore((s) => {
    if (!connectionId) return null;
    const host = selectClaudeSession(sessionId)(s)?.viewers.find((v) => v.id === LOCAL_VIEWER);
    if (host) return anyPersonLabel(t, host);
    return s.remoteConnections.find((c) => c.id === connectionId)?.name ?? null;
  });
  return useCallback(
    ({ sender, unknown_sender }) => {
      if (unknown_sender) return anyPersonLabel(t, { name: "", role: "" });
      if (!sender) return connectionId ? hostLabel : null;
      // A session that this person may not know of.
      if (!sender.name.trim()) return t("claude_chat_another_session");
      const role = sender.role ?? "";
      if (connectionId && sender.name === ownName && role === ownRole) return null;
      const label = anyPersonLabel(t, { name: sender.name, role });
      return connectionId && label === nameThere ? null : label;
    },
    [connectionId, hostLabel, nameThere, ownName, ownRole, t],
  );
}
