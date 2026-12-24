import { useCallback, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import {
  renameSession,
  restartSession,
  setSessionRemote,
  stopSession,
} from "../sessions/sessionActions";
import { ContextMenu, type ContextMenuItem } from "../shared/ContextMenu";
import { Icon } from "../ui";
import { openRow } from "./openRow";
import { rowButtonId } from "./SessionListRow";
import type { SessionRow } from "./sessionRows";

function focusRow(id: string) {
  requestAnimationFrame(() => document.getElementById(rowButtonId(id))?.focus());
}

export interface SessionMenu {
  /** Put this next to the list, not in a row. */
  menu: ReactNode;
  /** The row whose name is being edited. */
  renamingId: string | null;
  openMenu: (row: SessionRow, x: number, y: number) => void;
  finishRename: (row: SessionRow, name: string | null) => void;
}

/** The menu of a session row and what its items do. */
export function useSessionMenu(): SessionMenu {
  const { t } = useTranslation("dashboard");
  const { t: tChat } = useTranslation("chat");
  const [at, setAt] = useState<{ row: SessionRow; x: number; y: number } | null>(null);
  const [renamingId, setRenamingId] = useState<string | null>(null);

  const openMenu = useCallback((row: SessionRow, x: number, y: number) => setAt({ row, x, y }), []);

  const finishRename = useCallback(
    (row: SessionRow, name: string | null) => {
      setRenamingId((current) => (current === row.id ? null : current));
      focusRow(row.id);
      const sessionId = row.sessionId;
      if (!sessionId || !name || name === row.name) return;
      const { sessionsByWorkspace } = useAppStore.getState();
      const session = sessionsByWorkspace[row.workspaceId]?.find((s) => s.id === sessionId);
      if (session) void renameSession(session, name);
    },
    [],
  );

  const items = (row: SessionRow): ContextMenuItem[] => {
    const { sessionId } = row;
    const list: ContextMenuItem[] = [
      { label: t("menu_open"), icon: <Icon name="terminal" size={14} />, onSelect: () => openRow(row) },
    ];
    if (!sessionId) return list;
    // Only the machine that runs a session decides who may join it.
    if (row.claude && row.open && row.connectionId === null) {
      list.push({
        label: row.shared ? t("menu_unshare") : t("menu_share"),
        icon: <Icon name="remote" size={14} />,
        onSelect: () => {
          const s = useAppStore.getState();
          if (row.shared || s.localServerRunning) return setSessionRemote(sessionId, !row.shared, true);
          // The session's Remote panel has the step that is missing.
          s.askForRemotePanel(sessionId);
          s.setClaudeHistoryOpen(sessionId, false);
          openRow(row);
        },
      });
    }
    list.push({
      label: t("menu_rename"),
      icon: <Icon name="edit" size={14} />,
      onSelect: () => setRenamingId(row.id),
    });
    if (row.open) {
      list.push({ type: "separator" });
      if (row.claude) {
        list.push({
          label: tChat("claude_restart"),
          icon: <Icon name="refresh" size={14} />,
          onSelect: () => restartSession(row.workspaceId, sessionId),
        });
      }
      list.push(
        {
          label: t("menu_stop"),
          icon: <Icon name="stop" size={14} />,
          variant: "danger",
          onSelect: () => stopSession(sessionId),
        },
      );
    }
    return list;
  };

  return {
    menu: at && (
      <ContextMenu
        x={at.x}
        y={at.y}
        items={items(at.row)}
        onClose={() => setAt(null)}
        dataTestId="dashboard-session-menu"
      />
    ),
    renamingId,
    openMenu,
    finishRename,
  };
}
