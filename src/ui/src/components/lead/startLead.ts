import { createWorkspaceOrchestrated } from "../../hooks/useCreateWorkspace";
import { archiveChatSession, setAppSetting } from "../../services/tauri";
import { createLeadSession } from "../../services/tauri/chatSessions";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import { setScopeRemoteNow } from "../human-team/remoteScopes";
import { openSession } from "../sessions/sessionActions";

/** Where a lead works: on the files of a session that is there, or on a new
 *  copy of a project's code. */
export type LeadPlace = { workspaceId: string } | { repoId: string };

export interface LeadStart {
  place: LeadPlace;
  /** Sent as its first message, exactly like this. */
  text: string;
  /** Open every session there to people on other machines. */
  remote: boolean;
}

const CLAUDE = "anthropic";
export const START_LEAD_MODAL = "startLead";

/** Open the dialog that describes a lead session. */
export function askForLead(place: LeadPlace, error?: string): void {
  useAppStore.getState().openModal(START_LEAD_MODAL, { ...place, error });
}

/** Only Claude can lead, whatever agent new sessions have by default. */
async function setClaudeAsAgent(sessionId: string): Promise<void> {
  useAppStore.getState().setSelectedModelProvider(sessionId, CLAUDE);
  await setAppSetting(`model_provider:${sessionId}`, CLAUDE).catch((error: unknown) =>
    console.error("[lead] could not save its agent:", error),
  );
}

/** Before anything shows it, so that Claude starts once, open to others and
 *  with its message. */
async function prepare(lead: ChatSession, { text, remote }: LeadStart): Promise<void> {
  await setClaudeAsAgent(lead.id);
  if (remote) {
    await setScopeRemoteNow({ kind: "workspaces", id: lead.workspace_id }, true);
  }
  const store = useAppStore.getState();
  store.addChatSession(lead);
  // It is sent once Claude has started. A failure gives it back to the box.
  if (text.trim()) store.enqueueChatPrompt(lead.id, text);
}

/** Start a lead session and show it. False when nothing was started and the
 *  person knows why; rejects when it failed. */
export async function startLead(start: LeadStart): Promise<boolean> {
  const { place } = start;
  if ("workspaceId" in place) {
    const lead = await createLeadSession(place.workspaceId);
    await prepare(lead, start);
    openSession(place.workspaceId, lead.id);
    return true;
  }
  const created = await createWorkspaceOrchestrated(place.repoId, {
    beforeOpen: async ({ workspaceId, sessionId }) => {
      const lead = await createLeadSession(workspaceId);
      // The one that every new copy comes with has nothing to do.
      const closed = await archiveChatSession(sessionId, false).then(
        () => true,
        (error: unknown) => {
          console.error("[lead] could not close the empty session:", error);
          return false;
        },
      );
      await prepare(lead, start);
      // The row of the copy may have listed and selected it already.
      const store = useAppStore.getState();
      if (closed) store.removeChatSession(sessionId);
      store.selectSession(workspaceId, lead.id);
      return lead.id;
    },
  });
  return created !== null;
}
