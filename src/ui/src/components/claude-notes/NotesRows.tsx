import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import type { Workspace } from "../../types";
import type { ClaudeSessionEntry } from "../../types/claudeSession";
import { OverviewRow } from "../right-sidebar/overview/OverviewParts";
import { Icon } from "../ui";
import { INSTRUCTIONS_MODAL, MEMORY_MODAL } from "./notesModel";
import overview from "../right-sidebar/overview/Overview.module.css";

/** What Claude reads when it starts. The app shows the files itself, so
 *  they can be looked at while Claude works. */
export function NotesRows({
  session,
  workspace,
}: {
  session: ClaudeSessionEntry;
  workspace: Workspace;
}) {
  const { t } = useTranslation("panel");
  const project = useAppStore(
    (s) => s.repositories.find((r) => r.id === workspace.repository_id)?.name,
  );
  const open = (modal: string) =>
    useAppStore.getState().openModal(modal, {
      sessionId: session.chat_session_id,
      workspaceId: workspace.id,
      project: project ?? workspace.name,
      folder: workspace.worktree_path ?? "",
    });
  return (
    <>
      <OverviewRow
        icon={<Icon name="file-text" size={16} />}
        title={t("instructions_row")}
        onClick={() => open(INSTRUCTIONS_MODAL)}
      >
        <span className={overview.main}>{t("instructions")}</span>
      </OverviewRow>
      {/* Claude's notes are for the person at its computer. */}
      {session.connectionId === null && (
        <OverviewRow
          icon={<Icon name="brain" size={16} />}
          title={t("memory_row")}
          onClick={() => open(MEMORY_MODAL)}
        >
          <span className={overview.main}>{t("memory")}</span>
        </OverviewRow>
      )}
    </>
  );
}
