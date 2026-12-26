import { ask, message } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { chatCloseConfirmKind } from "../../hotkeys/contextActions";
import i18n from "../../i18n";
import {
  archiveChatSession,
  createChatSession,
  listChatSessions,
  renameChatSession,
} from "../../services/tauri";
import { stopAgent } from "../../services/tauri/chat";
import { forkClaudeSession, setClaudeSessionShared, stopClaudeSession } from "../../services/tauri/claudeSession";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import { createSerialGate, type SerialGate } from "../../utils/serialGate";
import { applySelectedModel } from "../chat/applySelectedModel";
import type { NewChatModelChoice } from "../chat/newChatMenuModel";
import { errorText } from "../claude-session/openError";
import { openSessionTerminal } from "../claude-session/openSessionTerminal";
import { otherViewers, ownViewerId } from "../claude-session/people";
import { restartClaudeSession } from "../claude-session/restartClaudeSession";
import { holderName } from "../claude-session/sessionAgent";
import { createProjectSession } from "../sidebar/workspaceActions";
import { mayOpenSessionsIn, sayOnlyHostOpens } from "./mayOpenSessions";
import { projectForNew } from "./projectForNew";
import { groupSessions } from "./sessionGroup";
import { sessionNameIn } from "./sessionName";

/** What a person can do with a session, the same from its row, the header,
 *  the dashboard and the keyboard. Failures are told in a toast. */

function sessionsOf(workspaceId: string): ChatSession[] {
  return useAppStore.getState().sessionsByWorkspace[workspaceId] ?? [];
}

function report(what: string, message: string, error: unknown): void {
  console.error(`[sessions] ${what} failed:`, error);
  useAppStore.getState().addToast(message);
}

const loading = new Map<string, Promise<void>>();
const LOAD_TRIES = 3;

async function load(workspaceId: string): Promise<void> {
  const ids = () => sessionsOf(workspaceId).map((s) => s.id).join();
  try {
    for (let tries = 1; ; tries++) {
      const before = ids();
      const sessions = await listChatSessions(workspaceId, false);
      // One was opened or closed meanwhile: this answer is too old.
      if (ids() !== before && tries < LOAD_TRIES) continue;
      useAppStore.getState().setSessionsForWorkspace(workspaceId, sessions ?? []);
      return;
    }
  } catch (error) {
    console.error("[sessions] load failed:", error);
    // The chat must not wait for a list that won't come.
    useAppStore.getState().markSessionsLoaded(workspaceId);
  } finally {
    loading.delete(workspaceId);
  }
}

/** Fetch a workspace's sessions. One request at a time. */
export function loadSessions(workspaceId: string): Promise<void> {
  const running = loading.get(workspaceId);
  if (running) return running;
  const next = load(workspaceId);
  loading.set(workspaceId, next);
  return next;
}

/** Show a session; its row must not stay hidden in a folded group. */
export function openSession(workspaceId: string, sessionId: string): void {
  const { main } = groupSessions(sessionsOf(workspaceId));
  if (main?.id !== sessionId) useAppStore.getState().setSessionFold(workspaceId, false);
  openSessionTerminal(workspaceId, sessionId);
}

const gates = new Map<string, SerialGate>();

/** Another session on the same files, opened. Clicks while one is on its
 *  way don't make more. `model` decides the agent; null keeps the default. */
export async function createNestedSession(
  workspaceId: string,
  model: NewChatModelChoice | null = null,
): Promise<void> {
  const project = projectForNew(workspaceId);
  if (project) return createProjectSession(project, model);
  if (!mayOpenSessionsIn(useAppStore.getState(), workspaceId)) return sayOnlyHostOpens();
  let gate = gates.get(workspaceId);
  if (!gate) gates.set(workspaceId, (gate = createSerialGate()));
  try {
    const session = await gate.run(async () => {
      const created = await createChatSession(workspaceId);
      if (model) {
        // The row exists: without the model it still opens, on the default.
        await applySelectedModel(created.id, model.model, model.provider).catch((error: unknown) =>
          console.error("[sessions] could not apply the model:", error),
        );
      }
      return created;
    });
    if (!session) return;
    useAppStore.getState().addChatSession(session);
    openSession(workspaceId, session.id);
  } catch (error) {
    report("create", i18n.t("sidebar:session_create_failed", { error: String(error) }), error);
  }
}

const forking = new Set<string>();

/** A second session with the conversation of this one so far, opened. */
export async function forkSession(workspaceId: string, sessionId: string): Promise<void> {
  if (forking.has(sessionId)) return;
  forking.add(sessionId);
  try {
    const fork = await forkClaudeSession(sessionId);
    useAppStore.getState().addChatSession(fork);
    openSession(workspaceId, fork.id);
  } catch (error) {
    const message = /NOTHING_TO_FORK/.test(String(error))
      ? i18n.t("chat:fork_nothing", { agent: holderName(sessionId) })
      : i18n.t("chat:fork_workspace_failed", { error: errorText(error) });
    report("fork", message, error);
  } finally {
    forking.delete(sessionId);
  }
}

async function askToClose(message: string): Promise<boolean> {
  return ask(message, {
    title: i18n.t("chat:session_close"),
    kind: "warning",
    okLabel: i18n.t("chat:tab_close"),
    cancelLabel: i18n.t("common:cancel"),
  }).catch(() => false);
}

/** The one question for closing all of these, or null when nothing is lost. */
function closeQuestion(workspaceId: string, closing: readonly ChatSession[]): string | null {
  const store = useAppStore.getState();
  const running = closing.filter((s) => s.agent_status === "Running");
  if (running.length > 1) {
    return i18n.t("chat:session_running_confirm_close_multi", { count: running.length });
  }
  const activeSessions = sessionsOf(workspaceId);
  const kinds = closing.map((session) => ({
    name: sessionNameIn(store, workspaceId, session.id),
    kind: chatCloseConfirmKind({
      session,
      activeSessions,
      isActiveSession:
        store.selectedWorkspaceId === workspaceId &&
        store.selectedSessionIdByWorkspaceId[workspaceId] === session.id,
      draft: store.chatDrafts[session.id] ?? null,
      pendingAttachmentsCount:
        (store.pendingAttachmentsBySession[session.id] ?? []).length +
        (store.composerDocRefs[session.id] ?? []).length,
    }),
  }));
  for (const [kind, key] of [
    ["running", "chat:session_running_confirm_close"],
    ["active", "chat:session_active_confirm_close"],
    ["last", "chat:session_last_confirm_close"],
  ] as const) {
    const found = kinds.find((k) => k.kind === kind);
    if (found) return i18n.t(key, { name: found.name });
  }
  return null;
}

async function closeNow(workspaceId: string, session: ChatSession): Promise<void> {
  const store = useAppStore.getState();
  const last = sessionsOf(workspaceId).filter((s) => s.status === "Active").length <= 1;
  const tabs =
    (store.diffTabsByWorkspace[workspaceId] ?? []).length +
    (store.fileTabsByWorkspace[workspaceId] ?? []).length;
  // The last one gets a successor only while something else keeps the
  // workspace open; else its empty page shows.
  const successor = await archiveChatSession(session.id, !(last && tabs === 0));
  const after = useAppStore.getState();
  after.removeChatSession(session.id);
  if (!successor) return;
  after.addChatSession(successor);
  after.selectSession(workspaceId, successor.id);
}

/** Close sessions, after one question if something would be lost. */
export async function closeSessions(workspaceId: string, closing: readonly ChatSession[]): Promise<void> {
  if (closing.length === 0) return;
  const question = closeQuestion(workspaceId, closing);
  if (question && !(await askToClose(question))) return;
  for (const session of closing) {
    try {
      await closeNow(workspaceId, session);
    } catch (error) {
      report("close", i18n.t("sidebar:session_close_failed", { error: String(error) }), error);
      return;
    }
  }
}

export async function renameSession(session: ChatSession, value: string): Promise<void> {
  const name = value.trim();
  if (!name || name === session.name) return;
  try {
    await renameChatSession(session.id, name);
    useAppStore.getState().updateChatSession(session.id, { name, name_edited: true });
  } catch (error) {
    report("rename", i18n.t("chat:claude_rename_failed"), error);
  }
}

/** Ending Claude ends it for everyone, so ask when someone else is there. */
async function agreed(sessionId: string, question: string, okLabel: string): Promise<boolean> {
  const state = useAppStore.getState();
  const claude = state.claudeSessions[sessionId];
  if (!claude || otherViewers(claude, ownViewerId(state, claude)).length === 0) return true;
  return ask(question, {
    title: i18n.t("chat:claude_session_label", { agent: holderName(sessionId) }),
    kind: "warning",
    okLabel,
    cancelLabel: i18n.t("common:cancel"),
  }).catch(() => false);
}

/** The sessions this one opened, and those they opened, whose Claude runs. */
function runningBelow(sessionId: string): string[] {
  const { sessionsByWorkspace, claudeSessions } = useAppStore.getState();
  const own = Object.values(sessionsByWorkspace).find((all) => all.some((s) => s.id === sessionId));
  const below = new Set([sessionId]);
  // A parent stands before its children, except after they were moved.
  for (let grown = true; grown; ) {
    grown = false;
    for (const { id, parent_session_id: parent } of own ?? []) {
      if (!parent || below.has(id) || !below.has(parent)) continue;
      below.add(id);
      grown = true;
    }
  }
  below.delete(sessionId);
  return [...below].filter((id) => id in claudeSessions);
}

/** Which of them to stop, or null when the person changed their mind. */
async function whatToStop(sessionId: string): Promise<{ withChildren: boolean } | null> {
  const confirm = i18n.t("chat:claude_stop_confirm", { agent: holderName(sessionId) });
  const children = runningBelow(sessionId).length;
  if (children === 0) {
    return (await agreed(sessionId, confirm, i18n.t("chat:claude_stop")))
      ? { withChildren: false }
      : null;
  }
  const state = useAppStore.getState();
  const claude = state.claudeSessions[sessionId];
  const others = claude && otherViewers(claude, ownViewerId(state, claude)).length > 0;
  const [yes, no] = [i18n.t("panel:lead_stop_all"), i18n.t("panel:lead_stop_only")];
  const question = i18n.t("panel:lead_stop_question", { count: children });
  const answer = await message(others ? `${confirm}\n\n${question}` : question, {
    title: i18n.t("chat:claude_session_label", { agent: holderName(sessionId) }),
    kind: "warning",
    buttons: { yes, no, cancel: i18n.t("common:cancel") },
  }).catch(() => null);
  return answer === yes || answer === no ? { withChildren: answer === yes } : null;
}

export async function stopSession(sessionId: string): Promise<void> {
  const store = useAppStore.getState();
  if (!store.claudeSessions[sessionId]) {
    // Like Stop in the chat: what is queued waits for the person.
    if ((store.queuedMessages[sessionId]?.length ?? 0) > 0) {
      store.setQueuedMessageAutoDispatchPaused(sessionId, true);
    }
    try {
      await stopAgent(sessionId);
    } catch (error) {
      report("stop", i18n.t("chat:claude_stop_failed", { agent: holderName(sessionId) }), error);
    }
    return;
  }
  const what = await whatToStop(sessionId);
  if (!what) return;
  const stopping = [sessionId, ...(what.withChildren ? runningBelow(sessionId) : [])];
  for (const id of stopping) store.setClaudeStopAsked(id, true);
  try {
    await (what.withChildren ? stopClaudeSession(sessionId, true) : stopClaudeSession(sessionId));
  } catch (error) {
    for (const id of stopping) store.setClaudeStopAsked(id, false);
    report("stop", i18n.t("chat:claude_stop_failed", { agent: holderName(sessionId) }), error);
  }
}

/** Claude starts again when its session is on the screen, so show it. */
export async function restartSession(workspaceId: string, sessionId: string): Promise<void> {
  if (!(await agreed(sessionId, i18n.t("chat:claude_restart_confirm", { agent: holderName(sessionId) }), i18n.t("chat:claude_restart")))) return;
  try {
    await restartClaudeSession(sessionId);
    openSession(workspaceId, sessionId);
  } catch (error) {
    report("restart", i18n.t("chat:claude_stop_failed", { agent: holderName(sessionId) }), error);
  }
}

/** `tell`: say what turning it on means, where nothing on screen does. */
export async function setSessionRemote(sessionId: string, on: boolean, tell = false): Promise<void> {
  try {
    const next = await setClaudeSessionShared(sessionId, on);
    if (next) useAppStore.getState().applyClaudeSessionChanged(next);
    if (on && tell) {
      const reach = i18n.t("chat:claude_shared_alone");
      useAppStore.getState().addToast(i18n.t("chat:claude_share_on_told", { reach }));
    }
  } catch (error) {
    report("remote", i18n.t("chat:claude_share_failed"), error);
  }
}

/** Claude's own id of this session, or else of any in the workspace. */
export async function copyClaudeSessionId(workspaceId: string, sessionId: string | null): Promise<void> {
  if (sessionsOf(workspaceId).length === 0) await loadSessions(workspaceId);
  const sessions = sessionsOf(workspaceId);
  const id =
    sessions.find((s) => s.id === sessionId)?.session_id ??
    (sessionId ? null : sessions.find((s) => s.session_id)?.session_id);
  const { addToast } = useAppStore.getState();
  if (!id) return void addToast(i18n.t("sidebar:context_no_claude_session_id"));
  await writeText(id);
  addToast(i18n.t("sidebar:context_copied_claude_session_id"));
}
