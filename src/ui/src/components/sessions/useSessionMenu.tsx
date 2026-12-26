import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { useTranslation } from "react-i18next";
import { getHotkeyLabel } from "../../hotkeys/display";
import { isMacHotkeyPlatform } from "../../hotkeys/platform";
import { openInEditor, openUrl, openWorkspaceInTerminal } from "../../services/tauri";
import { selectClaudeView } from "../../stores/slices/claudeChatSlice";
import type { SessionPlace } from "../../stores/slices/sessionListSlice";
import { useAppStore } from "../../stores/useAppStore";
import { launchPinnedPromptInNewSession } from "../chat/pinnedPromptLaunch";
import { chooseView } from "../claude-chat/sessionView";
import { agentName } from "../claude-session/sessionAgent";
import { useSessionSurface } from "../claude-session/useSessionSurface";
import { hasSeveralSessions, isScopeOn, setScopeRemote } from "../human-team/remoteScopes";
import { askForLead } from "../lead/startLead";
import { isScmLinkShown } from "../project/workspaceScmLink";
import type { ContextMenuItem } from "../shared/ContextMenu";
import { useArchiveDeletesBranch } from "../sidebar/useArchiveDeletesBranch";
import { useWorkspaceSleep } from "../sidebar/useWorkspaceSleep";
import { archiveWorkspaceRow, restoreWorkspaceRow } from "../sidebar/workspaceActions";
import { openNewTerminalTab } from "../terminal/terminalTabActions";
import { mayOpenSessionsIn } from "./mayOpenSessions";
import {
  closeSessions,
  copyClaudeSessionId,
  createNestedSession,
  openSession,
  restartSession,
  setSessionRemote,
  stopSession,
} from "./sessionActions";
import { buildSessionMenu } from "./sessionContextMenu";
import { groupSessions } from "./sessionGroup";
import { useNewSessionItems } from "./useNewSessionItems";

/**
 * Everything that can be done with a session, wherever its menu opens. Pass
 * the row's workspace, and its session when it has one.
 */
export function useSessionMenu(
  workspaceId: string,
  sessionId: string | null,
  place: SessionPlace,
): ContextMenuItem[] {
  const { t } = useTranslation(["sidebar", "chat"]);
  const { t: tCommon } = useTranslation("common");
  const ws = useAppStore((s) => s.workspaces.find((w) => w.id === workspaceId));
  const sessions = useAppStore((s) => s.sessionsByWorkspace[workspaceId]);
  const live = useAppStore((s) => (sessionId ? s.claudeSessions[sessionId] : undefined));
  const restarting = useAppStore((s) => !!sessionId && !!s.claudeRestarting[sessionId]);
  const view = useAppStore((s) => (sessionId ? selectClaudeView(sessionId)(s) : "chat"));
  const chatMissing = useAppStore(
    (s) => !!sessionId && s.claudeChats[sessionId]?.status === "missing",
  );
  const hasEarlier = useAppStore(
    (s) => !!sessionId && (s.chatMessages[sessionId]?.length ?? 0) > 0,
  );
  const earlierOpen = useAppStore((s) => !!sessionId && s.claudeHistoryOpen[sessionId] === true);
  const leadsFactory = useAppStore((s) =>
    s.factories.some((factory) => factory.lead_workspace_id === workspaceId),
  );
  const link = useAppStore((s) => s.workspaceScmLinks[workspaceId]);
  const linksEnabled = useAppStore((s) => s.projectViewIssuesPrsEnabled);
  const machineShared = useAppStore((s) => s.localServerRunning);
  // Null in an app that can't have leads either.
  const scopesKnown = useAppStore((s) => s.remoteScopes !== null);
  const several = useAppStore((s) => hasSeveralSessions(s, workspaceId));
  const projectOpen = useAppStore(
    (s) => !!ws && isScopeOn(s, { kind: "projects", id: ws.repository_id }),
  );
  const allOpen = useAppStore((s) => isScopeOn(s, { kind: "workspaces", id: workspaceId }));
  const keybindings = useAppStore((s) => s.keybindings);
  const mayAdd = useAppStore((s) => mayOpenSessionsIn(s, workspaceId));
  const isClaude = useSessionSurface(sessionId) === "terminal";
  const archiveDeletesBranch = useArchiveDeletesBranch(true);
  const { sleep, wake } = useWorkspaceSleep();
  const newWith = useNewSessionItems(
    ws?.repository_id ?? null,
    (model) => void createNestedSession(workspaceId, model),
    async (pin) => openSession(workspaceId, await launchPinnedPromptInNewSession(pin, workspaceId)),
  );

  if (!ws) return [];
  const { addToast, openModal, ...store } = useAppStore.getState();
  const { main, nested } = groupSessions(sessions);
  const session = sessions?.find((s) => s.id === sessionId);
  const isNested = !!session && session.id !== main?.id;
  const active = ws.status === "Active";
  const here = !ws.remote_connection_id;
  const path = here ? ws.worktree_path : null;
  const awake = active && !ws.sleeping;
  const isMac = isMacHotkeyPlatform();
  const show = () => session && openSession(workspaceId, session.id);

  return buildSessionMenu(
    t,
    {
      nested: isNested,
      archived: !active,
      sleeping: ws.sleeping === true,
      agent: live && agentName(live.agent ?? "claude"),
      running: live ? "claude" : session?.agent_status === "Running" ? "agent" : null,
      view: isClaude && awake && !chatMissing ? view : null,
      remote: !machineShared || !live ? "later" : live.shared ? "on" : "off",
      earlierOpen,
      archiveDeletesBranch: here && !ws.in_project && archiveDeletesBranch,
      inProject: here && ws.in_project === true,
    },
    {
      newNested: awake && mayAdd ? () => createNestedSession(workspaceId) : undefined,
      newWith: awake && here ? newWith : undefined,
      newLead: awake && here && scopesKnown ? () => askForLead({ workspaceId }) : undefined,
      remoteForAll:
        // While the whole project is open, its own switch decides.
        here && scopesKnown && !projectOpen && (several || allOpen)
          ? {
              on: allOpen,
              set: (on) => setScopeRemote({ kind: "workspaces", id: workspaceId }, on),
            }
          : undefined,
      setRemote:
        session && isClaude && awake && here ? (on) => setSessionRemote(session.id, on, true) : undefined,
      openRemote:
        session && isClaude && awake && here
          ? () => {
              store.askForRemotePanel(session.id);
              store.setClaudeHistoryOpen(session.id, false);
              show();
            }
          : undefined,
      rename: leadsFactory && !isNested
        ? undefined
        : session || here
          ? () => store.setRenamingSession({ id: session?.id ?? ws.id, place })
          : undefined,
      renameDisabledReason:
        leadsFactory && !isNested ? t("context_rename_factory_lead_disabled") : undefined,
      setView: session
        ? (next) => {
            store.setClaudeHistoryOpen(session.id, false);
            store.updateClaudeView(session.id, (v) => chooseView(v, next));
            show();
          }
        : undefined,
      history:
        session && isClaude && awake
          ? () => {
              show();
              store.setClaudeSentOpen(session.id, true);
            }
          : undefined,
      earlierChat:
        session && isClaude && hasEarlier
          ? () => {
              store.setClaudeHistoryOpen(session.id, !earlierOpen);
              show();
            }
          : undefined,
      link:
        link && isScmLinkShown(link.kind, linksEnabled)
          ? {
              label: `${tCommon(link.kind === "pr" ? "workspace_header_kind_pr" : "workspace_header_kind_issue")} #${link.number}`,
              open: () => openUrl(link.url),
            }
          : undefined,
      markUnread: active
        ? () => {
            store.markWorkspaceAsUnread(workspaceId);
            addToast(t("context_marked_as_unread"));
          }
        : undefined,
      restart: session && !restarting ? () => restartSession(workspaceId, session.id) : undefined,
      stop: session && !restarting ? () => stopSession(session.id) : undefined,
      sleep: path && active ? () => sleep(workspaceId) : undefined,
      wake: path && active ? () => wake(workspaceId) : undefined,
      openFolder: path ? () => openInEditor(path) : undefined,
      openInTerminal: path ? () => openWorkspaceInTerminal(path) : undefined,
      newTerminalTab:
        path && awake
          ? async () => {
              store.selectWorkspace(workspaceId);
              await openNewTerminalTab(workspaceId);
            }
          : undefined,
      goToFile: awake
        ? () => {
            store.selectWorkspace(workspaceId);
            store.openCommandPaletteFileMode();
          }
        : undefined,
      copyPath: path
        ? async () => {
            await writeText(path);
            addToast(t("context_copied_working_directory"));
          }
        : undefined,
      copyClaudeId: here || session?.session_id
        ? () => copyClaudeSessionId(workspaceId, isNested ? sessionId : null)
        : undefined,
      close:
        session && (isNested || nested.length > 0)
          ? () => closeSessions(workspaceId, [session])
          : undefined,
      closeOtherNested:
        isNested && nested.length > 1
          ? () =>
              closeSessions(
                workspaceId,
                nested.map((n) => n.session).filter((s) => s.id !== sessionId),
              )
          : undefined,
      archive: active ? () => archiveWorkspaceRow(workspaceId) : undefined,
      restore: !active && here ? () => restoreWorkspaceRow(workspaceId) : undefined,
      delete: here
        ? () =>
            openModal("deleteWorkspace", {
              wsId: ws.id,
              wsName: ws.name,
              checkLoss: active && !ws.in_project && ws.worktree_path !== null,
              inProject: ws.in_project === true,
            })
        : undefined,
    },
    {
      newNested: getHotkeyLabel("global.new-tab", keybindings, isMac) ?? undefined,
      close: getHotkeyLabel("global.close-tab", keybindings, isMac) ?? undefined,
    },
  );
}
