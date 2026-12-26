import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ClaudeChatView } from "../claude-chat/ClaudeChatView";
import {
  callTerminal,
  chooseView,
  reasonOver,
  type SessionViewState,
} from "../claude-chat/sessionView";
import { StartQuestion } from "../claude-chat/StartQuestion";
import { DropPlace } from "../claude-chat/files/DropPlace";
import { DockNote } from "../claude-chat/DockNote";
import { useClaudeChat } from "../claude-chat/useClaudeChat";
import { useClaudeSending, type SendToClaude } from "../claude-chat/useClaudeSending";
import { LOCAL_VIEWER } from "../../types/claudeSession";
import { selectClaudeView } from "../../stores/slices/claudeChatSlice";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { selectTerminalViewActive } from "../../stores/slices/terminalSlice";
import { selectFilePaneOpen, useAppStore } from "../../stores/useAppStore";
import { usePendingChatPrompt } from "../chat/usePendingChatPrompt";
import { Button, LoadingLabel } from "../ui";
import { LazyFactoryView, lazyView } from "../factory/lazyView";
import type { ClaudeHistoryProps } from "./ClaudeHistory";
import { ClaudeSessionEndCard, exitDetail, exitTitle } from "./ClaudeSessionEndCard";
import { claudeNeedsYou, claudeStatusState } from "./claudeStatus";
import { interruptClaude } from "./membership";
import { useChatMember } from "./useChatMember";
import { ClaudeSessionHeader } from "./ClaudeSessionHeader";
import { ClaudeSignInCard } from "./ClaudeSignInCard";
import { ClaudeTerminal, type ClaudeTerminalHandle, type TerminalSize } from "./ClaudeTerminal";
import { anyPersonLabel, otherViewers, ownViewerId } from "./people";
import { KeyStrips } from "./KeyStrips";
import { notSentText, waitsInTerminal } from "./openError";
import { MessageWaitsStrip } from "./MessageWaitsStrip";
import { agentName, holderName, useSessionAgent } from "./sessionAgent";
import { switchAgent } from "./switchAgent";
import { SentPromptsPanel } from "./SentPromptsPanel";
import { Strip } from "./Strip";
import { useStays } from "./useStays";
import { STARTING_MS, useSettled } from "./useSettled";
import { useTerminalSignIn } from "./useTerminalSignIn";
import styles from "./ClaudeSession.module.css";

// Only for sessions from before they were terminals: loaded when it is opened.
const ClaudeHistory = lazyView(() => import("./ClaudeHistory").then((m) => m.ClaudeHistory));
const HISTORY = [ClaudeHistory];

const SIZE_NOTE_DELAY_MS = 1000;
/** A question that the chat can show comes this soon after the news of it. */
const START_QUESTION_MS = 800;
/** The chat doesn't stay over a terminal that takes longer to be drawn. */
const TERMINAL_MS = 700;
/** So long that a person wants to see what is going on. */
const LONG_START_MS = 20_000;
/** Shorter than this on screen is only passing by. */
const PASSING_MS = 250;

interface ClaudeSessionPaneProps extends ClaudeHistoryProps {
  isRemote: boolean;
  /** Why the workspace's own setup failed, when it did. */
  environmentError: string | null;
  onRetryEnvironment: () => void;
}

const TEXT_SHOWN = 80;

function firstLine(text: string): string {
  const whole = text.trim();
  const line = whole.split("\n", 1)[0].slice(0, TEXT_SHOWN);
  return line === whole ? line : `${line}…`;
}

/**
 * A Claude Code session: the real `claude`, in a terminal that fills the
 * pane. Mount it with the session's id as `key`.
 */
export function ClaudeSessionPane({
  sessionId,
  workspaceId,
  isRemote,
  environmentError,
  onRetryEnvironment,
  ...historyProps
}: ClaudeSessionPaneProps) {
  const { t } = useTranslation(["chat", "common"]);
  const session = useAppStore(selectClaudeSession(sessionId));
  const end = useAppStore((s) => s.claudeSessionEnds[sessionId]);
  const hasHistory = useAppStore((s) => (s.chatMessages[sessionId]?.length ?? 0) > 0);
  const historyWanted = useAppStore((s) => s.claudeHistoryOpen[sessionId] === true);
  const setHistoryOpen = useAppStore((s) => s.setClaudeHistoryOpen);
  const clearEnd = useAppStore((s) => s.clearClaudeSessionEnd);
  const historyOpen = hasHistory && historyWanted;
  const uncovered = useAppStore(
    (s) =>
      s.selectedWorkspaceId === workspaceId &&
      !(s.filePaneFull && selectFilePaneOpen(s)) &&
      !selectTerminalViewActive(s),
  );

  // Another machine shows it only while it shares the session, and an older
  // one doesn't keep it.
  const keepsSent = !session || session.last_prompt !== undefined;
  const mayReadSent =
    !isRemote || (keepsSent && end?.kind !== "unshared" && end?.kind !== "old-peer");
  const sentOpen = useAppStore((s) => s.claudeSentOpen[sessionId] === true) && mayReadSent;
  // False for a list that was open when the person came to this session.
  const [sentAsked, setSentAsked] = useState(false);
  const sentId = useId();
  const sentButtonRef = useRef<HTMLButtonElement>(null);
  const showSent = (open: boolean) => {
    setSentAsked(open);
    useAppStore.getState().setClaudeSentOpen(sessionId, open);
    if (open) return;
    if (terminalRef.current && view === "terminal" && !historyOpen) terminalRef.current.focus();
    else sentButtonRef.current?.focus();
  };

  const terminalRef = useRef<ClaudeTerminalHandle>(null);
  const terminalLayerRef = useRef<HTMLDivElement>(null);
  // One terminal per run of Claude: a new one mounts when an end is over.
  const [run, setRun] = useState({ count: 0, end });
  if (run.end !== end) {
    setRun({ count: run.end && !end ? run.count + 1 : run.count, end });
  }
  const runs = !!session && !end;
  // The run whose screen is drawn here. Its last lines stay readable after
  // Claude ended.
  const [drawnRun, setDrawnRun] = useState<number | null>(null);
  const drawn = drawnRun === run.count;
  const lastScreen = drawn && end?.kind === "exited";
  const [room, setRoom] = useState<TerminalSize | null>(null);
  // On its way from the old run to the next: no end to show.
  const busy = useAppStore((s) => s.claudeRestarting[sessionId] === true);
  // Another agent takes over: it starts when the one before has ended.
  const handingOver = useAppStore((s) => s.sessionHandOvers[sessionId]);
  const holder = useSessionAgent(sessionId);
  // Until then the one before is on its way out: nothing of it counts any more.
  const oldEnds = !!handingOver && (!session || (session.agent ?? "claude") !== handingOver);
  const newAsks = !!handingOver && !oldEnds && claudeNeedsYou(session?.waiting);
  // While it restarts or goes to another agent, an end is only a step of that.
  const shownEnd = busy ? undefined : end;
  const agent = agentName(holder);
  const backToClaude = holder === "claude" || isRemote ? null : () => void switchAgent(sessionId, "claude");
  const [notice, setNotice] = useState<{
    text: string;
    about: "keys" | "action";
    /** What to do about it is in the terminal. */
    inTerminal?: boolean;
  } | null>(null);

  const { chat, reload } = useClaudeChat(sessionId);
  const wantedView = useAppStore(selectClaudeView(sessionId));
  // The run whose conversation this pane has shown: it can be read on after
  // Claude ended, also when its terminal was never built.
  const [talkedRun, setTalkedRun] = useState<number | null>(null);
  const talks = runs && chat.status === "ready" && chat.started;
  if (talks && talkedRun !== run.count) setTalkedRun(run.count);
  const chatStays = talkedRun === run.count && end?.kind === "exited";
  // Instead of a terminal there may be only the reason why there is none.
  const view = shownEnd && !lastScreen && !(chatStays && wantedView === "chat") ? "terminal" : wantedView;
  const { question } = chat;
  const [putAway, setPutAway] = useState<string | null>(null);
  const questionOpen = runs && view === "chat" && !historyOpen && !!question && putAway !== question.id;
  const hostName = useAppStore((s) => {
    const connection = s.workspaces.find((w) => w.id === workspaceId)?.remote_connection_id;
    return connection ? s.remoteConnections.find((c) => c.id === connection)?.name : undefined;
  });
  const refused = useAppStore((s) => s.claudeTrustRefused[sessionId] === true);
  // What the app sends by itself comes after what Claude asks at its start.
  const takesMessages =
    !question && (talks || (runs && (chat.status === "missing" || chat.status === "failed")));
  const working = !!session && claudeStatusState(session) === "running";
  const interrupt = () =>
    void interruptClaude(sessionId).catch((error) => {
      console.error("[claude-session]", error);
      setNotice({ text: t("claude_keys_failed", { agent }), about: "keys" });
    });
  const deliver = useClaudeSending(sessionId, chat, working, interrupt);
  const send = useCallback<SendToClaude>(
    async (...message) => {
      await deliver(...message);
      // What kept the one before from being sent is over.
      setNotice((current) => (current?.about === "action" ? null : current));
    },
    [deliver, setNotice],
  );
  const updateView = (change: (view: SessionViewState) => SessionViewState) =>
    useAppStore.getState().updateClaudeView(sessionId, change);

  // Either view starts Claude when none runs: not for someone who clicks past.
  const stays = useStays(PASSING_MS);
  // Also before it is in the list: its folder may take a while to prepare.
  const starting = (runs || (!end && stays)) && chat.status === "ready" && !chat.started && !question;
  const startTakes = useSettled(starting, STARTING_MS);
  const startTakesLong = useSettled(starting, LONG_START_MS);
  // Claude may ask things at its start that only its own screen can show. That
  // it is slow is no sign of one: a busy computer needs seconds.
  const asksAtStart = useSettled(
    starting && session?.waiting?.at_start === true,
    START_QUESTION_MS,
  );
  const { started } = chat;
  // What can be shown here needs no terminal.
  const questionId = question?.id;
  useEffect(() => {
    if (!questionId) return;
    const store = useAppStore.getState();
    store.setClaudeTrustRefused(sessionId, false);
    store.updateClaudeView(sessionId, (v) => reasonOver(reasonOver(v, "start"), "command"));
  }, [questionId, sessionId]);
  // Why the terminal came up by itself.
  const calledBy = useAppStore((s) =>
    view === "terminal" ? s.claudeViews[sessionId]?.called : null,
  );
  useEffect(() => {
    const { updateClaudeView } = useAppStore.getState();
    if (started) updateClaudeView(sessionId, (v) => reasonOver(v, "start"));
    else if (asksAtStart) updateClaudeView(sessionId, (v) => callTerminal(v, "start"));
  }, [asksAtStart, started, sessionId]);

  const sendFailed = (error: unknown) => {
    setNotice({ text: notSentText(t, error, agent), about: "action", inTerminal: waitsInTerminal(error) });
  };
  const openTerminal = () => {
    setHistoryOpen(sessionId, false);
    updateView((v) => chooseView(v, "terminal"));
  };

  // One failed while the person was elsewhere.
  const notSent = useAppStore((s) => s.claudeNotSent[sessionId] === true) && uncovered;
  useEffect(() => {
    if (!notSent) return;
    const why = useAppStore.getState().claudeNotSentWhy[sessionId];
    useAppStore.getState().setClaudeNotSent(sessionId, false);
    setNotice({ text: notSentText(t, why, holderName(sessionId)), about: "action", inTerminal: waitsInTerminal(why) });
  }, [notSent, sessionId, t]);

  const markDrawn = useCallback(() => setDrawnRun(run.count), [run.count, setDrawnRun]);

  const ownId = useAppStore((s) => (session ? ownViewerId(s, session) : null));
  const others = session ? otherViewers(session, ownId) : [];
  const host = session?.viewers.find((viewer) => viewer.id === LOCAL_VIEWER);
  const hostPerson = host && anyPersonLabel(t, { ...host, role: "" });

  const retry = () => {
    useAppStore.getState().setClaudeTrustRefused(sessionId, false);
    clearEnd(sessionId);
  };

  // Prompts the app was asked to start this session with.
  const { signsIn, messageWaits } = useTerminalSignIn(sessionId, runs);
  usePendingChatPrompt(takesMessages && !signsIn ? sessionId : null, async (content) => {
    try {
      await send(content);
    } catch (error) {
      sendFailed(error);
      if (view === "chat") useAppStore.getState().setChatInputPrefill(content);
      else terminalRef.current?.insert(content);
      throw error;
    }
  });

  // Text other parts of the app put "in the message box". The chat has a real one.
  const prefill = useAppStore((s) => s.chatInputPrefill);
  const append = useAppStore((s) => s.chatInputAppend);
  useEffect(() => {
    if (!drawn || end || view === "chat" || (!prefill && !append)) return;
    const store = useAppStore.getState();
    if (prefill) store.setChatInputPrefill(null);
    if (append) store.setChatInputAppend(null);
    terminalRef.current?.insert([prefill, append].filter(Boolean).join("\n"));
    terminalRef.current?.focus();
  }, [drawn, end, view, prefill, append]);

  // Behind the chat there is no terminal, because drawing what Claude prints
  // is most of the work of a session, seen or not. The last screen of a Claude
  // that ended draws nothing any more, and can't be had again.
  const showTerminal = end ? lastScreen : view === "terminal" && (runs || stays);
  if (drawn && !showTerminal) setDrawnRun(null);
  // Until then the terminal is an empty page between two full ones.
  const [linesOf, setLinesOf] = useState<number | null>(null);
  if (linesOf !== null && !showTerminal) setLinesOf(null);
  const comes = showTerminal && talks && !historyOpen && linesOf !== run.count;
  const chatStaysOver = !useSettled(comes, TERMINAL_MS) && comes;
  const markLines = useCallback(() => setLinesOf(run.count), [run.count]);
  useChatMember({
    sessionId,
    workspaceId,
    isRemote,
    wanted: view === "chat" && !end && stays,
    run: run.count,
  });

  // "Search in chat" searches the terminal while that is what's on screen.
  const searchAsked = useAppStore((s) => s.chatSearch[workspaceId]?.open === true);
  useEffect(() => {
    if (!searchAsked || historyOpen) return;
    const store = useAppStore.getState();
    store.updateClaudeView(sessionId, (v) => chooseView(v, "terminal"));
    // This runs again when it is built.
    if (!terminalRef.current && !end) return;
    store.closeChatSearch(workspaceId);
    terminalRef.current?.openSearch();
  }, [searchAsked, historyOpen, workspaceId, sessionId, showTerminal, end]);

  // A message queued for this session that could not be sent.
  const unsent = useAppStore((s) => s.queuedMessages[sessionId]?.find((m) => m.failed));

  const noticeSeen = useAppStore((s) => s.claudeNoticesSeen[sessionId] === true);
  const markNoticeSeen = useAppStore((s) => s.markClaudeNoticeSeen);

  const cramped =
    !!session &&
    !!room &&
    others.length > 0 &&
    (session.cols < room.cols || session.rows < room.rows);
  const showSizeNote = useSettled(cramped, SIZE_NOTE_DELAY_MS);

  const endNote =
    (lastScreen || chatStays) && !busy && end?.kind === "exited"
      ? refused
        ? t("start_refused")
        : exitTitle(t, end, holder)
      : null;
  const endLines = endNote && end?.kind === "exited" ? end.lastLines : undefined;
  const endDetail = endNote && end?.kind === "exited" ? exitDetail(t, end, holder) : null;
  return (
    <section className={styles.pane} aria-label={t("claude_session_label", { agent })}>
      <ClaudeSessionHeader
        sessionId={sessionId}
        workspaceId={workspaceId}
        view={chat.status === "missing" || (shownEnd && !lastScreen && !chatStays) ? null : view}
        onViewChange={(next) => {
          setHistoryOpen(sessionId, false);
          updateView((v) => chooseView(v, next));
        }}
        session={session}
        end={shownEnd}
        historyOpen={historyOpen}
        cramped={showSizeNote && view === "terminal"}
        sent={mayReadSent ? { id: sentId, open: sentOpen } : null}
        sentButtonRef={sentButtonRef}
        onSentChange={showSent}
      />
      {environmentError && (
        <Strip
          role="alert"
          action={
            <Button size="sm" onClick={onRetryEnvironment}>
              {t("retry_environment")}
            </Button>
          }
        >
          {environmentError}
        </Strip>
      )}
      {unsent && (
        <Strip
          role="alert"
          action={
            <Button
              size="sm"
              onClick={() => useAppStore.getState().retryQueuedMessage(sessionId, unsent.id)}
            >
              {t("common:retry")}
            </Button>
          }
          onDismiss={() => useAppStore.getState().removeQueuedMessage(sessionId, unsent.id)}
        >
          {t("claude_not_sent", { text: firstLine(unsent.content) })}
        </Strip>
      )}
      {notice && (
        <Strip
          role="alert"
          action={
            notice.inTerminal &&
            view === "chat" && (
              <Button
                size="sm"
                onClick={() => {
                  setNotice(null);
                  openTerminal();
                }}
              >
                {t("claude_ask_open_terminal")}
              </Button>
            )
          }
          onDismiss={() => setNotice(null)}
        >
          {notice.text}
        </Strip>
      )}
      {session?.permission_mode === "auto_root" && !noticeSeen && (
        <Strip role="note" onDismiss={() => markNoticeSeen(sessionId)}>
          {t("claude_auto_root")}
        </Strip>
      )}

      {runs && !isRemote && holder === "claude" && (
        // One that rests is about to start, with the key of now.
        <KeyStrips
          sessionId={sessionId}
          workspaceId={workspaceId}
          waiting={session.resting ? null : session.waiting}
        />
      )}

      {messageWaits && <MessageWaitsStrip sessionId={sessionId} workspaceId={workspaceId} />}

      {runs && calledBy && (
        <Strip role="note">
          {calledBy === "start"
            ? holder === "claude"
              ? t("start_in_terminal")
              : t("agent_asks_here", { agent })
            : t("command_in_terminal")}
        </Strip>
      )}

      <div className={styles.body}>
        {/* First, so that a search for the message box finds the chat's before
            the terminal's, which is there too. */}
        {chat.status !== "missing" && (!shownEnd || lastScreen || chatStays) && (
          <div
            className={
              chatStaysOver ? styles.over : historyOpen || view !== "chat" ? styles.covered : styles.layer
            }
            inert={historyOpen || view !== "chat" || questionOpen}
            onKeyDown={(e) => {
              if (e.key !== "Escape" || e.defaultPrevented || !working) return;
              // Not for the app, which knows nothing of Claude's own ways to stop.
              e.preventDefault();
              e.stopPropagation();
              interrupt();
            }}
          >
            <ClaudeChatView
              sessionId={sessionId}
              workspaceId={workspaceId}
              isRemote={isRemote}
              chat={chat}
              onScreen={uncovered && !historyOpen && view === "chat" && !questionOpen}
              leaving={chatStaysOver}
              // One that is sent while Claude starts waits in the line.
              ready={takesMessages || (runs && starting) || !!handingOver}
              working={working}
              onReload={reload}
              onSend={send}
              onSendFailed={sendFailed}
              onStop={interrupt}
              onOpenTerminal={openTerminal}
              ended={(lastScreen || chatStays) && !handingOver}
              handingOver={!!handingOver}
              oldEnds={oldEnds}
              endNote={
                endNote &&
                (backToClaude ? (
                  <DockNote
                    title={endNote}
                    detail={endDetail}
                    lines={endLines}
                    actions={[
                      { label: t("claude_try_again"), onClick: retry, primary: true },
                      { label: t("agent_back", { agent: agentName("claude") }), onClick: backToClaude },
                    ]}
                  />
                ) : (
                  <DockNote
                    title={endNote}
                    detail={endDetail}
                    lines={endLines}
                    action={t(refused ? "start_ask_again" : "claude_restart")}
                    onAction={retry}
                  />
                ))
              }
            >
              {startTakesLong && !oldEnds ? (
                <DockNote
                  title={t("start_takes_long", { agent })}
                  action={t("claude_ask_open_terminal")}
                  onAction={openTerminal}
                />
              ) : (
                (handingOver ? !newAsks : startTakes) && (
                  <div className={styles.startingLine}>
                    <LoadingLabel
                      label={
                        handingOver
                          ? t("agent_handing_over", { agent: agentName(handingOver) })
                          : t("claude_starting", { agent })
                      }
                    />
                  </div>
                )
              )}
              {runs && question && !questionOpen && !oldEnds && (
                <DockNote
                  title={t("start_put_away")}
                  action={t("start_show")}
                  onAction={() => setPutAway(null)}
                />
              )}
            </ClaudeChatView>
          </div>
        )}
        {showTerminal && (
          <div
            className={historyOpen || view === "chat" ? styles.covered : styles.layer}
            ref={terminalLayerRef}
            inert={historyOpen || view === "chat"}
            data-cramped={showSizeNote || undefined}
          >
            {/* As a terminal does: the path is what is put there. Paths of this
                machine say nothing on another one. */}
            <DropPlace
              target={terminalLayerRef}
              active={!isRemote && uncovered && !historyOpen && view === "terminal"}
              onPaths={(paths) => terminalRef.current?.insert(paths.join("\n"))}
            />
            <ClaudeTerminal
              key={run.count}
              ref={terminalRef}
              sessionId={sessionId}
              workspaceId={workspaceId}
              isRemote={isRemote}
              onScreen={uncovered && !historyOpen && view === "terminal"}
              onRoomChange={setRoom}
              onReady={markDrawn}
              onDrawn={markLines}
              onWriteResult={(delivered) =>
                setNotice((current) =>
                  delivered
                    ? current?.about === "keys"
                      ? null
                      : current
                    : { text: t("claude_keys_failed", { agent }), about: "keys" },
                )
              }
            />
          </div>
        )}
        {questionOpen && (
          <StartQuestion
            key={question.id}
            sessionId={sessionId}
            question={question}
            machine={hostName ?? t("start_this_machine")}
            waitsFor={isRemote ? (hostPerson ?? hostName ?? t("start_the_host")) : null}
            onScreen={uncovered}
            onRefused={() => useAppStore.getState().setClaudeTrustRefused(sessionId, true)}
            onClose={() => setPutAway(question.id)}
            onTerminal={() => updateView((v) => callTerminal(v, "start"))}
          />
        )}
        {handingOver && !showTerminal && !historyOpen && view === "terminal" && (!end || busy) && (
          <div className={styles.starting}>
            <LoadingLabel label={t("agent_handing_over", { agent: agentName(handingOver) })} />
          </div>
        )}
        {shownEnd && !lastScreen && !historyOpen && view === "terminal" &&
          (shownEnd.kind === "signed-out" && !isRemote ? (
            <ClaudeSignInCard
              sessionId={sessionId}
              workspaceId={workspaceId}
              onTerminal={() => {
                // By hand, so that it stays: Claude starts like any other time,
                // with its sign-in open.
                updateView((v) => chooseView(v, "terminal"));
                useAppStore.getState().setClaudeTerminalSignIn(sessionId, true);
                retry();
              }}
            />
          ) : (
            <ClaudeSessionEndCard
              end={shownEnd}
              isRemote={isRemote}
              refused={refused}
              onRetry={retry}
              agent={holder}
              onBackToClaude={backToClaude}
            />
          ))}
        {historyOpen && (
          <LazyFactoryView
            views={HISTORY}
            fallback={
              <div className={styles.historyLoading}>
                <LoadingLabel />
              </div>
            }
          >
            <ClaudeHistory
              sessionId={sessionId}
              workspaceId={workspaceId}
              onBack={() => setHistoryOpen(sessionId, false)}
              {...historyProps}
            />
          </LazyFactoryView>
        )}
        {sentOpen && (
          <SentPromptsPanel
            id={sentId}
            sessionId={sessionId}
            latest={session?.last_prompt?.id ?? null}
            takeFocus={sentAsked}
            onClose={() => showSent(false)}
          />
        )}
      </div>

      {endNote && lastScreen && !historyOpen && view === "terminal" && (
        <Strip
          role="status"
          lines={endLines}
          action={
            <>
              <Button variant="primary" size="sm" onClick={retry}>
                {t(backToClaude ? "claude_try_again" : "claude_restart")}
              </Button>
              {backToClaude && (
                <Button size="sm" onClick={backToClaude}>
                  {t("agent_back", { agent: agentName("claude") })}
                </Button>
              )}
            </>
          }
        >
          {endDetail ? `${endNote}. ${endDetail}` : endNote}
        </Strip>
      )}
    </section>
  );
}
