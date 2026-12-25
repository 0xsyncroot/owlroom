import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { listClaudeNotes } from "../../services/tauri/claudeNotes";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeNote, ClaudeNotes } from "../../types/claudeNotes";
import { MessageMarkdown } from "../chat/MessageMarkdown";
import { startMessage } from "../claude-chat/draftBox";
import prose from "../claude-chat/ClaudeProse.module.css";
import { chooseView } from "../claude-chat/sessionView";
import { errorText } from "../claude-session/openError";
import { openSession } from "../sessions/sessionActions";
import { Button, LoadingLabel, Mascot } from "../ui";
import { cx } from "../ui/cx";
import { NotesDialog } from "./NotesDialog";
import { ago } from "./notesModel";
import styles from "./ClaudeNotes.module.css";

/** What Claude saved about a project by itself. */
export function MemoryModal() {
  const { t } = useTranslation(["panel", "common"]);
  const { sessionId, workspaceId } = useAppStore((s) => s.modalData) as {
    sessionId: string;
    workspaceId: string;
  };
  const closeModal = useAppStore((s) => s.closeModal);
  const [found, setFound] = useState<ClaudeNotes | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [chosen, setChosen] = useState<string | null>(null);
  useEffect(() => {
    listClaudeNotes(sessionId).then(setFound, setError);
  }, [sessionId]);

  const notes = found?.notes ?? [];
  const shown = notes.find((note) => note.path === chosen) ?? notes[0];
  const nameOf = (note: ClaudeNote) => (note.is_index ? t("memory_index") : note.title);
  const askToEdit = (note: ClaudeNote) => {
    closeModal();
    startMessage(sessionId, t("memory_edit_message", { path: note.path }));
    useAppStore.getState().updateClaudeView(sessionId, (view) => chooseView(view, "chat"));
    openSession(workspaceId, sessionId);
  };

  return (
    <NotesDialog
      title={t("memory")}
      onClose={closeModal}
      wide
      actions={
        <Button variant="primary" onClick={closeModal}>
          {t("common:done")}
        </Button>
      }
    >
      <p className={cx(styles.hint, styles.about)}>{t("memory_hint")}</p>
      {shown ? (
        <div className={styles.panes}>
          <nav className={styles.list} aria-label={t("memory_saved")}>
            <h4 className={styles.listTitle}>{t("memory_saved")}</h4>
            {notes.map((note) => (
              <button
                key={note.path}
                type="button"
                className={cx(styles.note, note === shown && styles.noteShown)}
                aria-current={note === shown || undefined}
                title={nameOf(note)}
                onClick={() => setChosen(note.path)}
              >
                {nameOf(note)}
              </button>
            ))}
          </nav>
          <Shown key={shown.path} note={shown} name={nameOf(shown)} onEdit={() => askToEdit(shown)} />
        </div>
      ) : error !== null ? (
        <p className={styles.error} role="alert">
          {errorText(error)}
        </p>
      ) : found ? (
        <div className={styles.none}>
          <Mascot pose="idle" size={64} />
          <p className={styles.hint}>{t("memory_none")}</p>
        </div>
      ) : (
        <LoadingLabel />
      )}
    </NotesDialog>
  );
}

function Shown({ note, name, onEdit }: { note: ClaudeNote; name: string; onEdit: () => void }) {
  const { t, i18n } = useTranslation("panel");
  const [now] = useState(() => Date.now());
  return (
    <article className={styles.shown}>
      <h4 className={styles.noteTitle}>{name}</h4>
      <p className={styles.path}>{note.path}</p>
      {note.saved_ms !== null && (
        <p className={styles.hint}>
          {t("memory_when", { when: ago(note.saved_ms, now, i18n.language) })}
        </p>
      )}
      <div>
        <Button size="sm" onClick={onEdit}>
          {t("memory_edit")}
        </Button>
      </div>
      <div
        className={cx(styles.noteText, prose.prose)}
        tabIndex={0}
        role="region"
        aria-label={name}
      >
        <MessageMarkdown content={note.text} />
        {note.cut && <p className={styles.hint}>{t("memory_cut")}</p>}
      </div>
    </article>
  );
}
