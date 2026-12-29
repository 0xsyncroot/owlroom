import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { NotesDialog } from "../claude-notes/NotesDialog";
import { errorText } from "../claude-session/openError";
import { ModalMascotState } from "../modals/ModalMascotState";
import { Button, LoadingLabel } from "../ui";
import type { ToolSession } from "./sessionTools";
import styles from "./SessionTools.module.css";

interface SessionToolDialogProps {
  title: string;
  /** Whose they are, in front of the folder. */
  about: string;
  workspaceId: string;
  /** Null: nothing is known yet. */
  count: number | null;
  loading: boolean;
  error: unknown;
  /** What it says without an answer, while it waits, and when there is none. */
  texts: { failed: string; loading: string; none: string };
  onReload: () => void;
  /** At the left end of the buttons. */
  more?: ReactNode;
  /** Between the list and the buttons, once there is a list. */
  below?: ReactNode;
  /** In the place of the ones to reload and to close it. */
  buttons?: ReactNode;
  /** Without the folder behind `about`. */
  hidesFolder?: boolean;
  children: ReactNode;
}

export const useToolSession = () => useAppStore((s) => s.modalData) as ToolSession;

/** A list of what the program of a session can use, and its buttons. */
export function SessionToolDialog({
  title,
  about,
  workspaceId,
  count,
  loading,
  error,
  texts,
  onReload,
  more,
  below,
  buttons,
  hidesFolder,
  children,
}: SessionToolDialogProps) {
  const { t } = useTranslation(["panel", "common"]);
  const closeModal = useAppStore((s) => s.closeModal);
  const folder = useAppStore((s) => s.workspaces.find((w) => w.id === workspaceId)?.worktree_path);
  const body = () => {
    if (count) return children;
    if (loading) {
      return (
        <ModalMascotState pose="working">
          <LoadingLabel label={texts.loading} />
        </ModalMascotState>
      );
    }
    if (error === null) return <ModalMascotState pose="idle">{texts.none}</ModalMascotState>;
    return (
      <div className={styles.failed} role="alert">
        <p>{texts.failed}</p>
        <p className={styles.why}>{errorText(error)}</p>
      </div>
    );
  };
  return (
    <NotesDialog
      title={title}
      onClose={closeModal}
      actions={
        <>
          <div className={styles.more}>{more}</div>
          {buttons ?? (
            <>
              <Button onClick={onReload} disabled={loading}>
                {t("tools_reload")}
              </Button>
              <Button variant="primary" onClick={closeModal}>
                {t("common:done")}
              </Button>
            </>
          )}
        </>
      }
    >
      <p className={styles.about}>
        {about}
        {folder && !hidesFolder && <span className={styles.folder}>{folder}</span>}
      </p>
      <div className={styles.body} data-short={below ? "" : undefined} aria-busy={loading}>
        {body()}
      </div>
      {!!count && below}
    </NotesDialog>
  );
}
