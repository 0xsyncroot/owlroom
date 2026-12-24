import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { openUrl } from "../../services/tauri";
import { WorkspaceActions } from "../chat/WorkspaceActions";
import {
  formatWorkspaceTotals,
  useWorkspaceUsageTotals,
} from "../chat/workspaceUsageTotals";
import {
  RightSidebarToggle,
  useOuterOwnsRightSidebarToggle,
} from "./PanelToggles";
import { SessionHeading, SessionPlaceText } from "../sessions/SessionHeading";
import { PanelHeader } from "./PanelHeader";
import { isScmLinkShown } from "../project/workspaceScmLink";
import styles from "./WorkspacePanelHeader.module.css";
import { Icon } from "../ui";

/** Header above everything of a session that isn't its Claude: the name with
 *  its menu, `project / branch` in mono, its token and cost totals, and the
 *  action group. The drag/title-bar chrome is delegated to
 *  the shared `PanelHeader` so the global Dashboard and project-scoped views
 *  render identical-feeling toolbars. */
export function WorkspacePanelHeader() {
  const { t } = useTranslation("common");
  const { t: tChat } = useTranslation("chat");
  const selectedWorkspaceId = useAppStore((s) => s.selectedWorkspaceId);
  const ws = useAppStore((s) =>
    s.selectedWorkspaceId
      ? s.workspaces.find((w) => w.id === s.selectedWorkspaceId)
      : undefined,
  );
  // The issue/PR breadcrumb is part of the project-view issues/PRs
  // feature, so it stays gated behind the same flag.
  const projectViewEnabled = useAppStore((s) => s.projectViewIssuesPrsEnabled);
  const scmLink = useAppStore((s) =>
    selectedWorkspaceId ? s.workspaceScmLinks[selectedWorkspaceId] : undefined,
  );
  const totals = useWorkspaceUsageTotals(ws?.id ?? null);
  const totalsLine = formatWorkspaceTotals(totals, tChat);
  const outerOwnsRightSidebarToggle = useOuterOwnsRightSidebarToggle();

  // "What is this workspace for" — the issue/PR it was spun up against.
  // Clicking opens the source in the browser.
  const scmLinkEl =
    scmLink && isScmLinkShown(scmLink.kind, projectViewEnabled) ? (
      <button
        type="button"
        className={styles.scmLink}
        title={t("workspace_header_scm_link_title", {
          kind:
            scmLink.kind === "pr"
              ? t("workspace_header_kind_pr")
              : t("workspace_header_kind_issue"),
          number: scmLink.number,
          title: scmLink.title,
        })}
        onClick={() => void openUrl(scmLink.url)}
      >
        <Icon name="issue" size={14} className={styles.scmLinkIcon} aria-hidden />
        <span className={styles.scmLinkNumber}>#{scmLink.number}</span>
        <span className={styles.scmLinkTitle}>{scmLink.title}</span>
      </button>
    ) : null;

  const left = ws ? (
    <span className={styles.headerLeft}>
      <SessionHeading workspaceId={ws.id} />
      <SessionPlaceText workspaceId={ws.id} />
      {scmLinkEl}
    </span>
  ) : null;

  return (
    <PanelHeader
      left={left}
      right={
        <>
          {totalsLine && (
            <span className={styles.totals} data-testid="workspace-header-totals">
              {totalsLine}
            </span>
          )}
          <WorkspaceActions worktreePath={ws?.worktree_path ?? null} />
          {!outerOwnsRightSidebarToggle && <RightSidebarToggle />}
        </>
      }
    />
  );
}
