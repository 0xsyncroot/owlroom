import { useCallback, useId, useRef, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { listRewindPoints, rewindClaudeSession } from "../../services/tauri/claudeConversations";
import { useAppStore } from "../../stores/useAppStore";
import type { Restore } from "../../types/claudeConversation";
import { putBack } from "../claude-chat/draftBox";
import { chooseView } from "../claude-chat/sessionView";
import { ago } from "../claude-notes/notesModel";
import { errorText } from "../claude-session/openError";
import { useClaudeCommand } from "../right-sidebar/overview/useClaudeCommand";
import { openSession } from "../sessions/sessionActions";
import { Button, Icon, LoadingLabel, SegmentedControl, nextRovingIndex } from "../ui";
import { SessionToolDialog, useToolSession } from "./SessionToolDialog";
import styles from "./SessionTools.module.css";
import { useAsked } from "./useAsked";

const RESTORES: readonly Restore[] = ["talk", "talk_and_files", "files"];

/** The messages of a session, to go back to before one of them. What comes
 *  after the chosen one is shown as gone. */
export function RewindModal() {
  const { t, i18n } = useTranslation(["panel", "common"]);
  const { sessionId, workspaceId } = useToolSession();
  const ask = useCallback(() => listRewindPoints(sessionId), [sessionId]);
  const { answer, loading, error, reload } = useAsked(ask);
  const { off, run } = useClaudeCommand(workspaceId, sessionId);
  const [at, setAt] = useState(0);
  const [restore, setRestore] = useState<Restore>("talk");
  const [going, setGoing] = useState(false);
  const [failed, setFailed] = useState<unknown>(null);
  const [now] = useState(Date.now);
  const rows = useRef<(HTMLButtonElement | null)[]>([]);
  const whatId = useId();
  const closeModal = useAppStore((s) => s.closeModal);

  const points = answer?.found ?? [];
  const isOff = off !== null || going || points.length === 0;
  const goBack = async () => {
    if (isOff) return;
    setGoing(true);
    setFailed(null);
    try {
      const { text } = await rewindClaudeSession(sessionId, points[at].id, restore);
      closeModal();
      if (text) {
        putBack(sessionId, text);
        useAppStore.getState().updateClaudeView(sessionId, (view) => chooseView(view, "chat"));
      }
      openSession(workspaceId, sessionId);
    } catch (e) {
      console.error("[session-tools] Claude did not go back:", e);
      setFailed(e);
    } finally {
      setGoing(false);
    }
  };
  const move = (e: KeyboardEvent) => {
    const next = nextRovingIndex(e.key, at, points.map(() => going), "vertical");
    if (next === null) return;
    e.preventDefault();
    setAt(next);
    rows.current[next]?.focus();
  };
  const inTerminal = () => {
    closeModal();
    run("/rewind");
  };
  return (
    <SessionToolDialog
      title={t("rewind_title")}
      about={t("rewind_about")}
      hidesFolder
      workspaceId={workspaceId}
      count={answer && points.length}
      loading={loading}
      error={error}
      texts={{ failed: t("rewind_failed"), loading: t("rewind_loading"), none: t("rewind_none") }}
      onReload={reload}
      more={
        <Button variant="ghost" disabled={off !== null || going} title={off ?? undefined} onClick={inTerminal}>
          <Icon name="terminal" />
          {t("rewind_in_terminal")}
        </Button>
      }
      below={
        <div className={styles.restore}>
          <span id={whatId}>{t("rewind_what")}</span>
          <SegmentedControl
            size="sm"
            aria-labelledby={whatId}
            value={restore}
            onChange={setRestore}
            options={RESTORES.map((value) => ({ value, label: t(`rewind_${value}`), disabled: going }))}
          />
          <p className={styles.hint} role={failed === null ? undefined : "alert"} data-failed={failed !== null}>
            {failed !== null
              ? errorText(failed)
              : (off ?? t(restore === "talk" ? "rewind_keeps_files" : "rewind_changes_files"))}
          </p>
        </div>
      }
      buttons={
        <>
          <Button onClick={closeModal}>{t("common:cancel")}</Button>
          <Button variant="primary" disabled={isOff} title={off ?? undefined} onClick={() => void goBack()}>
            {going ? <LoadingLabel label={t("rewind_going")} /> : t("rewind_go")}
          </Button>
        </>
      }
    >
      <div role="radiogroup" aria-label={t("rewind_title")} onKeyDown={move}>
        {points.map((point, n) => (
          <button
            key={point.id}
            ref={(el) => {
              rows.current[n] = el;
            }}
            type="button"
            role="radio"
            aria-checked={n === at}
            tabIndex={n === at ? 0 : -1}
            autoFocus={n === 0}
            disabled={going}
            className={styles.talk}
            data-gone={n < at && restore !== "files"}
            onClick={(e) => {
              setAt(n);
              // Not every web view does that by itself.
              e.currentTarget.focus();
            }}
            onDoubleClick={() => void goBack()}
          >
            <span className={styles.message}>{point.text}</span>
            <span className={styles.when}>{ago(point.at_ms, now, i18n.language)}</span>
          </button>
        ))}
      </div>
    </SessionToolDialog>
  );
}
