import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { getClaudeInstructions, saveClaudeInstructions } from "../../services/tauri/claudeNotes";
import { remoteConnectionForSession } from "../../services/tauri/remoteRouting";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeInstructions, Whose } from "../../types/claudeNotes";
import { errorText, isMissingOnHost } from "../claude-session/openError";
import { useMachine } from "../machines/machine";
import { shortPath } from "../right-sidebar/overview/overviewModel";
import { Button, Icon, LoadingLabel, SegmentedControl } from "../ui";
import { NotesDialog } from "./NotesDialog";
import { changedOnes, isChangedMeanwhile, type Drafts } from "./notesModel";
import styles from "./ClaudeNotes.module.css";

/** What people wrote for Claude to read when it starts. */
export function InstructionsModal() {
  const { t } = useTranslation(["panel", "common"]);
  const { sessionId, project = "", folder = "" } = useAppStore((s) => s.modalData) as {
    sessionId: string;
    project?: string;
    folder?: string;
  };
  const closeModal = useAppStore((s) => s.closeModal);
  const [files, setFiles] = useState<ClaudeInstructions | null>(null);
  const [drafts, setDrafts] = useState<Drafts>({});
  const [whose, setWhose] = useState<Whose>("project");
  const [error, setError] = useState<unknown>(null);
  const [saving, setSaving] = useState(false);
  const saveButton = useRef<HTMLButtonElement>(null);
  const connectionId = remoteConnectionForSession(sessionId);

  const load = useCallback(
    () => getClaudeInstructions(sessionId).then(setFiles, setError),
    [sessionId],
  );
  useEffect(() => void load(), [load]);

  const file = files?.[whose] ?? null;
  const changed = files ? changedOnes(files, drafts) : [];
  const readOnly = connectionId !== null || !!file?.read_only;

  const save = async () => {
    if (!files || saving) return;
    setSaving(true);
    setError(null);
    let now = files;
    for (const one of changed) {
      try {
        const saved = await saveClaudeInstructions(
          sessionId,
          one,
          drafts[one] ?? "",
          files[one]?.stamp ?? null,
        );
        now = { ...now, [one]: saved };
        setFiles(now);
      } catch (e) {
        console.error("Failed to save the instructions:", e);
        setWhose(one);
        setError(e);
        setSaving(false);
        return;
      }
    }
    closeModal();
  };
  // What somebody wrote doesn't go with a click beside the dialog.
  const leave = () => (changed.length ? saveButton.current?.focus() : closeModal());
  const showNew = () => {
    setDrafts(({ [whose]: _, ...others }) => others);
    setError(null);
    void load();
  };

  return (
    <NotesDialog
      title={whose === "user" ? t("instructions_user") : t("instructions_title", { project })}
      onClose={leave}
      actions={
        changed.length ? (
          <>
            <Button variant="ghost" disabled={saving} onClick={closeModal}>
              {t("instructions_discard")}
            </Button>
            <Button ref={saveButton} variant="primary" disabled={saving} onClick={() => void save()}>
              {t("common:save")}
            </Button>
          </>
        ) : (
          <Button variant="primary" onClick={closeModal}>
            {t("common:done")}
          </Button>
        )
      }
    >
      {files?.local && whose !== "user" && (
        <SegmentedControl
          aria-label={t("instructions")}
          value={whose}
          onChange={setWhose}
          options={[
            { value: "project", label: t("instructions_project") },
            { value: "local", label: t("instructions_local") },
          ]}
        />
      )}
      {files && (
        <p className={styles.hint}>
          {connectionId ? (
            <OnMachine connectionId={connectionId} />
          ) : (
            t(file?.read_only ? "instructions_read_only" : `instructions_${whose}_hint`)
          )}
        </p>
      )}
      {file ? (
        <textarea
          // Each has its own cursor and its own steps to undo.
          key={whose}
          className={styles.text}
          aria-label={file.path}
          value={drafts[whose] ?? file.text}
          placeholder={readOnly ? t("instructions_none") : t("instructions_empty")}
          readOnly={readOnly}
          spellCheck={false}
          onChange={(e) => setDrafts({ ...drafts, [whose]: e.target.value })}
        />
      ) : error === null ? (
        <LoadingLabel />
      ) : null}
      {error !== null && (
        <p className={styles.error} role="alert">
          {isMissingOnHost(error)
            ? t("instructions_old_host")
            : isChangedMeanwhile(error)
              ? t("instructions_changed")
              : errorText(error)}
          {isChangedMeanwhile(error) && (
            <button type="button" className={styles.link} onClick={showNew}>
              {t("instructions_show_new")}
            </button>
          )}
        </p>
      )}
      {file && (
        <div className={styles.foot}>
          <span className={styles.path} title={file.path}>
            {shortPath(file.path, folder)}
          </span>
          {files?.user && (
            <button
              type="button"
              className={styles.link}
              onClick={() => setWhose(whose === "user" ? "project" : "user")}
            >
              {whose === "user" && <Icon name="chevron-left" size={14} />}
              {whose === "user" ? t("instructions_back") : t("instructions_user")}
              {whose !== "user" && <Icon name="chevron-right" size={14} />}
            </button>
          )}
        </div>
      )}
    </NotesDialog>
  );
}

function OnMachine({ connectionId }: { connectionId: string }) {
  const { t } = useTranslation("panel");
  return t("instructions_on_machine", { machine: useMachine(connectionId).label });
}
