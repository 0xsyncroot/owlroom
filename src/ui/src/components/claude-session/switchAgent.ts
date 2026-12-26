import i18n from "../../i18n";
import { getSessionAgents, switchSessionAgent } from "../../services/tauri/claudeSession";
import { selectSessionAgent } from "../../stores/slices/sessionAgentsSlice";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import type { SessionAgent, SessionAgentBusy } from "../../types/claudeSession";
import type { StoredAttachment } from "../../types/chat";
import { putBack } from "../claude-chat/draftBox";
import { onTheWay } from "../claude-chat/pendingPrompts";
import { forPeople } from "../claude-chat/teamTags";
import { THIS_MACHINE } from "../../stores/slices/claudeTeamSlice";
import { blockText, isBlock } from "./agentBlock";
import { claudeNeedsYou } from "./claudeStatus";
import { errorText } from "./openError";
import { ownViewerId } from "./people";
import { waitForEnd } from "./restartClaudeSession";
import { agentName } from "./sessionAgent";

/** What the program of each is called where missing ones are told. */
const PROGRAM: Record<SessionAgent, string> = { claude: "claude", codex: "codex", antigravity: "agy" };
const BUSY = /^AGENT_IS_BUSY:(working|asking|background)\b/;
const MISSING = /^MISSING_CLI:| is not installed\./;
/** The news of a missing program comes on its own, next to the error. */
const GUIDANCE_MS = 1000;
const SETTLE_MS = 300;

/** Of the answers on their way only the newest counts, and none that was
 *  asked for before a switch. */
const asked = new Map<string, number>();
const nextAsk = (sessionId: string) => {
  const ask = (asked.get(sessionId) ?? 0) + 1;
  asked.set(sessionId, ask);
  return ask;
};

/** Ask who can hold the session. Only for one of this machine. */
export async function loadSessionAgents(sessionId: string): Promise<void> {
  const ask = nextAsk(sessionId);
  try {
    const agents = await getSessionAgents(sessionId);
    if (agents && asked.get(sessionId) === ask) {
      useAppStore.getState().setSessionAgents(sessionId, agents);
    }
  } catch (error) {
    // The menu offers all of them then, and a click finds out.
    console.error("[claude-session] which agents there are:", error);
  }
}

/** Resolves once `done` holds, and to false when that takes too long. */
function until(done: (s: AppState) => boolean, timeoutMs?: number): Promise<boolean> {
  if (done(useAppStore.getState())) return Promise.resolve(true);
  return new Promise((resolve) => {
    const over = (is: boolean) => {
      unsubscribe();
      clearTimeout(timer);
      resolve(is);
    };
    const timer = timeoutMs === undefined ? undefined : setTimeout(() => over(false), timeoutMs);
    const unsubscribe = useAppStore.subscribe((s) => done(s) && over(true));
  });
}

/** How to install the program, whether or not that was put away before. */
async function showMissing(to: SessionAgent): Promise<void> {
  const known = await until((s) => s.lastMissingCli?.tool === PROGRAM[to], GUIDANCE_MS);
  const store = useAppStore.getState();
  if (known) store.openMissingCliModal();
  else store.addToast(i18n.t("chat:claude_missing_title", { agent: agentName(to) }));
}

/** It was not switched. */
async function refused(sessionId: string, to: SessionAgent, error: unknown): Promise<void> {
  const text = errorText(error);
  const store = useAppStore.getState();
  store.setSessionHandOver(sessionId, null);
  const busy = BUSY.exec(text)?.[1];
  if (busy) {
    store.setSessionSwitchAsked(sessionId, { to, busy: busy as SessionAgentBusy });
    return;
  }
  store.setSessionSwitchAsked(sessionId, null);
  void loadSessionAgents(sessionId);
  if (MISSING.test(text)) return showMissing(to);
  console.error("[claude-session] switch failed:", error);
  const why = isBlock(text) ? blockText(i18n.getFixedT(null, "chat"), text) : text;
  store.addToast(i18n.t("chat:agent_switch_failed", { agent: agentName(to), why }));
}

interface Unread {
  text: string;
  files: StoredAttachment[];
}

/** What people sent and the old agent has not read. One that is still on its
 *  way to the session comes back by itself. */
function unread(sessionId: string): Unread | null {
  const s = useAppStore.getState();
  const chat = s.claudeChats[sessionId];
  const session = s.claudeSessions[sessionId];
  if (!chat || !session) return null;
  const pending = (s.claudePendingPrompts[sessionId] ?? []).filter((prompt) => !prompt.sending);
  const waiting = onTheWay(pending, chat.queued, [], ownViewerId(s, session)).filter(
    (message) => message.from === null,
  );
  if (waiting.length === 0) return null;
  const names = (s.claudeTeams[THIS_MACHINE] ?? []).map(({ name }) => name);
  return {
    text: waiting
      .map(({ text }) => forPeople(text, names))
      .filter((text) => text.trim())
      .join("\n\n"),
    files: waiting.flatMap(({ files }) => files ?? []),
  };
}

function giveBackUnread(sessionId: string, { text, files }: Unread): void {
  const store = useAppStore.getState();
  if (files.length > 0) {
    const now = store.pendingAttachmentsBySession[sessionId] ?? [];
    store.setPendingAttachmentsForSession(sessionId, [...files, ...now]);
  }
  if (text) putBack(sessionId, text);
}

const hasStarted = (sessionId: string, to: SessionAgent) => (s: AppState) => {
  const live = s.claudeSessions[sessionId];
  const chat = s.claudeChats[sessionId];
  return (live?.agent ?? null) === to && (chat?.status !== "ready" || chat.started);
};

const hasFailed = (sessionId: string) => (s: AppState) =>
  sessionId in s.claudeSessionEnds && s.claudeRestarting[sessionId] !== true;

/** Say so until the new agent has started, or could not. */
async function endHandOver(sessionId: string, to: SessionAgent): Promise<void> {
  const over = (s: AppState) => s.sessionHandOvers[sessionId] !== to;
  for (;;) {
    await until((s) => over(s) || hasStarted(sessionId, to)(s) || hasFailed(sessionId)(s));
    if (!hasStarted(sessionId, to)(useAppStore.getState())) break;
    // The news of its process may come before the news that it starts.
    await new Promise((resolve) => setTimeout(resolve, SETTLE_MS));
    if (hasStarted(sessionId, to)(useAppStore.getState())) break;
  }
  if (!over(useAppStore.getState())) useAppStore.getState().setSessionHandOver(sessionId, null);
}

/**
 * Hand a session of this machine to another agent. The old one ends, and the
 * session opens with the new one as it does after a restart. While the old one
 * has something to do, a card asks first, unless `stopWork`. What goes wrong
 * is told to the person here.
 */
export async function switchAgent(sessionId: string, to: SessionAgent, stopWork = false): Promise<void> {
  const store = useAppStore.getState();
  const from = selectSessionAgent(sessionId)(store);
  if (from === to || store.claudeRestarting[sessionId]) return;
  const left = unread(sessionId);
  const live = store.claudeSessions[sessionId];
  store.setSessionSwitchAsked(sessionId, null);
  // The card about its work comes instead, as far as is known here.
  if (stopWork || !live || (live.state !== "running" && !claudeNeedsYou(live.waiting))) {
    store.setSessionHandOver(sessionId, to);
  }
  store.setClaudeRestarting(sessionId, true);
  try {
    try {
      await switchSessionAgent(sessionId, to, stopWork);
    } catch (error) {
      // Not awaited: the session may be used meanwhile.
      return refused(sessionId, to, error);
    }
    nextAsk(sessionId);
    store.setSessionHandOver(sessionId, to);
    if (left) giveBackUnread(sessionId, left);
    store.setClaudePendingPrompts(
      sessionId,
      (useAppStore.getState().claudePendingPrompts[sessionId] ?? []).filter((prompt) => prompt.sending),
    );
    try {
      await waitForEnd(sessionId);
    } catch {
      store.setSessionHandOver(sessionId, null);
      store.addToast(i18n.t("chat:claude_stop_failed", { agent: agentName(from) }));
      return;
    } finally {
      store.setSessionHolder(sessionId, to);
    }
    store.clearClaudeSessionEnd(sessionId);
  } finally {
    store.setClaudeRestarting(sessionId, false);
  }
  void endHandOver(sessionId, to);
}

/** For a message that is sent while the session goes from one agent to the
 *  next: resolves when the old one is out of the way. The host starts the new
 *  one for it by itself, also when nobody has the session in front of them. */
export async function untilHandedOver(sessionId: string): Promise<void> {
  await until(
    (s) =>
      !(sessionId in s.sessionHandOvers) || s.claudeRestarting[sessionId] !== true,
  );
}
