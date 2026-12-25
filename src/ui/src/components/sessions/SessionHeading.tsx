import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { formatWorkspaceTotals, useWorkspaceUsageTotals } from "../chat/workspaceUsageTotals";
import { openRowMenuAt } from "../sidebar/openRowMenu";
import { RowNameField } from "../sidebar/RowNameField";
import { renameWorkspaceRow } from "../sidebar/workspaceActions";
import { Icon } from "../ui";
import { renameSession } from "./sessionActions";
import { groupSessions, sessionNameOrNull } from "./sessionGroup";
import { useSessionName } from "./sessionName";
import styles from "./SessionHeading.module.css";

/** The name of the open session, above whatever is shown of it. Its arrow
 *  and a right click open the same menu as its row in the sidebar. */
export function SessionHeading({ workspaceId }: { workspaceId: string }) {
  const { t } = useTranslation(["sidebar", "chat"]);
  const ws = useAppStore((s) => s.workspaces.find((w) => w.id === workspaceId));
  const sessions = useAppStore((s) => s.sessionsByWorkspace[workspaceId]);
  const openId = useAppStore((s) => s.selectedSessionIdByWorkspaceId[workspaceId] ?? null);
  const { main } = groupSessions(sessions);
  const session = sessions?.find((s) => s.id === openId && s.status === "Active") ?? main;
  // A lead's row is named by its factory.
  const fixedName = useAppStore(
    (s) => session === main && s.factories.some((f) => f.lead_workspace_id === workspaceId),
  );
  const nameId = session?.id ?? workspaceId;
  const renaming = useAppStore(
    (s) => s.renamingSession?.place === "header" && s.renamingSession.id === nameId,
  );
  const menuOpen = useAppStore((s) => s.rowMenu?.place === "header");
  const title = useSessionName(session, ws, main?.id);
  if (!ws) return null;

  const store = useAppStore.getState();
  const menu = { kind: "session", workspaceId, sessionId: session?.id ?? null } as const;
  const done = () => store.setRenamingSession(null);
  return (
    // Nothing in here moves the window.
    <div className={styles.heading} onMouseDown={(e) => e.stopPropagation()}>
      {renaming ? (
        <RowNameField
          className={styles.field}
          initialValue={sessionNameOrNull(session, ws, main?.id) ?? ""}
          ariaLabel={t("rename_workspace_aria")}
          onSubmit={(value) => {
            done();
            if (session) void renameSession(session, value);
            else void renameWorkspaceRow(workspaceId, value);
          }}
          onCancel={done}
        />
      ) : (
        <>
          <h1
            className={styles.name}
            title={title}
            onDoubleClick={
              fixedName
                ? undefined
                : () => store.setRenamingSession({ id: nameId, place: "header" })
            }
            onContextMenu={(e) => openRowMenuAt(e, menu, "header")}
          >
            {title}
          </h1>
          <button
            type="button"
            className={styles.arrow}
            aria-label={t("session_menu_aria", { name: title })}
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            data-tooltip={menuOpen ? undefined : t("chat:claude_session_menu")}
            data-tooltip-placement="bottom"
            onClick={(e) => openRowMenuAt(e, menu, "header")}
          >
            <Icon name="chevron-down" size={14} />
          </button>
        </>
      )}
    </div>
  );
}

/** Where the session works. The rest of it is in the tooltip. */
export function SessionPlaceText({ workspaceId }: { workspaceId: string }) {
  const { t } = useTranslation("chat");
  const ws = useAppStore((s) => s.workspaces.find((w) => w.id === workspaceId));
  const repo = useAppStore((s) => s.repositories.find((r) => r.id === ws?.repository_id));
  const base = useAppStore((s) => (repo ? s.defaultBranches[repo.id] : undefined));
  const totals = formatWorkspaceTotals(useWorkspaceUsageTotals(workspaceId), t);
  if (!ws) return null;
  const project = repo?.name ?? ws.name;
  // Its own branch goes back to the base one some day.
  const branch =
    base && !ws.in_project ? `${ws.branch_name} › ${base.replace(/^origin\//, "")}` : ws.branch_name;
  const place = ws.in_project ? ws.worktree_path : `${project} / ${ws.name}`;
  const more = [place, branch, totals].filter(Boolean).join("\n");
  return (
    <span className={styles.place} title={more}>
      {[project, ws.branch_name].filter(Boolean).join(" / ")}
    </span>
  );
}
