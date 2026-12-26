import { memo, useCallback, useContext } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import { NotSentSign } from "../claude-session/NotSentSign";
import { SessionShareSign } from "../claude-session/SessionShareSign";
import { LevelsAbove } from "../machines/levels";
import { mayOpenSessionsIn } from "../sessions/mayOpenSessions";
import { closeSessions, createNestedSession, openSession, renameSession } from "../sessions/sessionActions";
import { sessionTitle } from "../sessions/sessionGroup";
import { useSessionName } from "../sessions/sessionName";
import { sessionSignal } from "../sessions/sessionRowState";
import { openRowMenuAt } from "./openRowMenu";
import { RowButtons } from "./RowButtons";
import { RowGlyph } from "./RowGlyph";
import { RowNameField } from "./RowNameField";
import styles from "./Sidebar.module.css";
import type { SessionDrag } from "./useSessionDrag";

/** Deeper than this the indent would leave no room for the name. */
const MAX_INDENT = 3;

/** A session that works on the same files as the row above it. */
export const SessionRow = memo(function SessionRow({
  session,
  depth,
  selected,
  drag,
}: {
  session: ChatSession;
  depth: number;
  selected: boolean;
  drag?: SessionDrag;
}) {
  const { t } = useTranslation("sidebar");
  const below = useContext(LevelsAbove);
  const { id, workspace_id: workspaceId } = session;
  const signal = useCallback((s: AppState) => sessionSignal(s, session.id, session), [session]);
  const renaming = useAppStore(
    (s) => s.renamingSession?.place === "sidebar" && s.renamingSession.id === id,
  );
  const menuOpen = useAppStore(
    (s) => s.rowMenu?.kind === "session" && s.rowMenu.place === "sidebar" && s.rowMenu.sessionId === id,
  );
  const canAdd = useAppStore(
    (s) =>
      s.workspaces.find((w) => w.id === workspaceId)?.sleeping !== true && mayOpenSessionsIn(s, workspaceId),
  );
  const { setRenamingSession } = useAppStore.getState();
  const own = sessionTitle(session);
  const title = useSessionName(session, null, null);
  const menu = { kind: "session", workspaceId, sessionId: id } as const;
  const dropping = drag?.dropTarget?.id === id ? drag.dropTarget.placement : null;

  return (
    <div
      role="treeitem"
      aria-level={2 + depth + below}
      aria-selected={selected}
      tabIndex={-1}
      data-sidebar-row=""
      data-session-row={id}
      data-workspace-id={workspaceId}
      data-rename-id={id}
      data-nested-session={id}
      data-drop-before={dropping === "before" || undefined}
      data-drop-after={dropping === "after" || undefined}
      data-menu-open={menuOpen || undefined}
      className={`${styles.wsItem} ${styles.nestedRow} ${selected ? styles.wsSelected : ""} ${drag?.draggingId === id ? styles.wsDragging : ""}`}
      style={{ "--nest-depth": Math.min(depth, MAX_INDENT) } as React.CSSProperties}
      onClick={() => {
        if (!drag?.justEnded()) openSession(workspaceId, id);
      }}
      onAuxClick={(e) => {
        if (e.button === 1) void closeSessions(workspaceId, [session]);
      }}
      onContextMenu={(e) => openRowMenuAt(e, menu)}
      {...drag?.getTabHandlers(session)}
    >
      <div className={styles.wsInfo}>
        {renaming ? (
          <RowNameField
            initialValue={own ?? ""}
            ariaLabel={t("rename_workspace_aria")}
            onSubmit={(value) => {
              setRenamingSession(null);
              void renameSession(session, value);
            }}
            onCancel={() => setRenamingSession(null)}
          />
        ) : (
          <span
            className={styles.wsName}
            title={title}
            onDoubleClick={() => setRenamingSession({ id, place: "sidebar" })}
          >
            <span className={styles.wsNameText}>{title}</span>
          </span>
        )}
      </div>
      <NotSentSign sessionId={id} />
      <SessionShareSign sessionId={id} />
      <RowGlyph signal={signal} openId={selected ? id : null} />
      <div className={styles.wsActions}>
        <RowButtons
          name={title}
          menu={menu}
          addLabel={t("session_new_nested")}
          onAdd={canAdd ? () => void createNestedSession(workspaceId) : undefined}
        />
      </div>
    </div>
  );
});
