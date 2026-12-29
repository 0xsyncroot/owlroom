import { useCallback, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { listClaudeConversations } from "../../services/tauri/claudeConversations";
import { useAppStore } from "../../stores/useAppStore";
import type { Conversation } from "../../types/claudeConversation";
import { ago } from "../claude-notes/notesModel";
import { useClaudeCommand } from "../right-sidebar/overview/useClaudeCommand";
import { openSession } from "../sessions/sessionActions";
import { Button, Icon, nextRovingIndex } from "../ui";
import { SessionToolDialog, useToolSession } from "./SessionToolDialog";
import { conversationsWith } from "./sessionTools";
import styles from "./SessionTools.module.css";
import { useAsked } from "./useAsked";

/** The arrow keys go through the list, and from the search box into it. */
function moveInList(e: KeyboardEvent<HTMLElement>) {
  if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
  const rows = [...e.currentTarget.querySelectorAll<HTMLElement>("input, button")];
  const at = rows.indexOf(document.activeElement as HTMLElement);
  const next = nextRovingIndex(e.key, at, rows.map(() => false), "vertical");
  if (next === null) return;
  e.preventDefault();
  rows[next].focus();
}

/** The earlier conversations in the folder of a session. A click goes on with
 *  one of them in this session. */
export function ResumeModal() {
  const { t, i18n } = useTranslation("panel");
  const { sessionId, workspaceId } = useToolSession();
  const ask = useCallback(() => listClaudeConversations(sessionId), [sessionId]);
  const { answer, loading, error, reload } = useAsked(ask);
  const { off, run } = useClaudeCommand(workspaceId, sessionId);
  const [query, setQuery] = useState("");
  const [now] = useState(Date.now);

  const resume = (one: Conversation) => {
    useAppStore.getState().closeModal();
    // Two at once would not see what the other one does.
    if (one.open_in) openSession(one.open_in.workspace_id, one.open_in.session_id);
    else run(`/resume ${one.id}`);
  };
  const inTerminal = () => {
    useAppStore.getState().closeModal();
    run("/resume");
  };
  const all = answer?.found ?? [];
  const shown = conversationsWith(all, query);
  return (
    <SessionToolDialog
      title={t("resume_title")}
      about={t("resume_about")}
      workspaceId={workspaceId}
      count={answer && all.length}
      loading={loading}
      error={error}
      texts={{ failed: t("resume_failed"), loading: t("resume_loading"), none: t("resume_none") }}
      onReload={reload}
      more={
        <Button variant="ghost" disabled={off !== null} title={off ?? undefined} onClick={inTerminal}>
          <Icon name="terminal" />
          {t("resume_in_terminal")}
        </Button>
      }
    >
      <div onKeyDown={moveInList}>
        <input
          type="search"
          className={styles.search}
          placeholder={t("resume_search")}
          aria-label={t("resume_search")}
          value={query}
          autoFocus
          onChange={(e) => setQuery(e.target.value)}
        />
        {off !== null && <p className={styles.quiet}>{off}</p>}
        {shown.length === 0 && <p className={styles.quiet}>{t("resume_no_match")}</p>}
        <ul className={styles.talks}>
          {shown.map((one) => (
            <li key={one.id}>
              <button
                type="button"
                className={styles.talk}
                disabled={off !== null && !one.open_in}
                onClick={() => resume(one)}
              >
                <span className={styles.talkTitle}>{one.title}</span>
                <span className={styles.when}>{ago(one.changed_ms, now, i18n.language)}</span>
                {one.began_with && <span className={styles.began}>{one.began_with}</span>}
                {one.open_in && <span className={styles.there}>{t("resume_open_there")}</span>}
              </button>
            </li>
          ))}
        </ul>
        {answer?.has_more && !query && (
          <p className={styles.quiet}>{t("resume_more", { count: all.length })}</p>
        )}
      </div>
    </SessionToolDialog>
  );
}
