import { createWorkspaceOrchestrated } from "../../hooks/useCreateWorkspace";
import i18n from "../../i18n";
import { archiveChatSession, setAppSetting } from "../../services/tauri";
import { createLeadSession } from "../../services/tauri/chatSessions";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import { createSerialGate } from "../../utils/serialGate";
import { projectForNew } from "../sessions/projectForNew";
import { openSession } from "../sessions/sessionActions";
import { fillInLeadTemplate } from "./leadTemplate";

/** Where a lead works: beside a session that is there, or in a project. */
export type LeadPlace = { workspaceId: string } | { repoId: string };

const CLAUDE = "anthropic";
const gate = createSerialGate();

/** Only Claude can lead, whatever agent new sessions have by default. Before
 *  anything shows the session, so that Claude starts once. */
async function createLeadIn(workspaceId: string): Promise<ChatSession> {
  const lead = await createLeadSession(workspaceId);
  useAppStore.getState().setSelectedModelProvider(lead.id, CLAUDE);
  await setAppSetting(`model_provider:${lead.id}`, CLAUDE).catch((error: unknown) =>
    console.error("[lead] could not save its agent:", error),
  );
  fillInLeadTemplate(lead.id);
  return lead;
}

async function leadInProject(repoId: string): Promise<void> {
  await createWorkspaceOrchestrated(repoId, {
    beforeOpen: async ({ workspaceId, sessionId }) => {
      const lead = await createLeadIn(workspaceId);
      // The one that every new row comes with has nothing to do.
      const closed = await archiveChatSession(sessionId, false).then(
        () => true,
        (error: unknown) => {
          console.error("[lead] could not close the empty session:", error);
          return false;
        },
      );
      const store = useAppStore.getState();
      store.addChatSession(lead);
      // The row may have listed and selected it already.
      if (closed) store.removeChatSession(sessionId);
      store.selectSession(workspaceId, lead.id);
      return lead.id;
    },
  });
}

async function leadBeside(workspaceId: string): Promise<void> {
  const lead = await createLeadIn(workspaceId);
  useAppStore.getState().addChatSession(lead);
  openSession(workspaceId, lead.id);
}

/** Open a session whose Claude splits the work and opens others for it. Its
 *  message box has the first message ready, but for the request. Clicks while
 *  one is on its way don't make more. */
export async function startLead(place: LeadPlace): Promise<void> {
  try {
    await gate.run(() => {
      if ("repoId" in place) return leadInProject(place.repoId);
      const project = projectForNew(place.workspaceId);
      return project ? leadInProject(project) : leadBeside(place.workspaceId);
    });
  } catch (error) {
    console.error("[lead] did not start:", error);
    const text = error instanceof Error ? error.message : String(error);
    useAppStore.getState().addToast(i18n.t("panel:lead_failed", { error: text }));
  }
}
