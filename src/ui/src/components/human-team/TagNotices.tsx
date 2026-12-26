import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import type { SessionTagged } from "../../types/claudeTeam";
import { showClaudePlace } from "../activity/useClaudePlace";
import { agentName, useSessionAgent } from "../claude-session/sessionAgent";
import { sessionNameIn } from "../sessions/sessionName";
import { SignDot } from "../sessions/SessionDot";
import { Button, Icon, Surface } from "../ui";
import { PersonDot } from "./PersonDot";
import styles from "./TagNotices.module.css";

const SHOWN_MS = 12_000;
/** The dots on the rows tell about the others. */
const AT_ONCE = 3;

/** Somebody, or Claude, needs this person in a session they aren't looking
 *  at. A click goes to the question. */
export function TagNotices() {
  const { t } = useTranslation("panel");
  const notices = useAppStore((s) => s.claudeTagNotices);
  return (
    // Always there, so that a screen reader hears what comes into it.
    <div className={styles.stack} role="status" aria-label={t("tag_notices")}>
      {notices.slice(-AT_ONCE).map((notice) => (
        <TagNotice key={notice.chat_session_id} notice={notice} />
      ))}
    </div>
  );
}

function TagNotice({ notice }: { notice: SessionTagged }) {
  const { t } = useTranslation(["panel", "common"]);
  const { chat_session_id: sessionId, workspace_id: workspaceId, by, text } = notice;
  const session = useAppStore((s) =>
    s.workspaces.some((w) => w.id === workspaceId)
      ? sessionNameIn(s, workspaceId, sessionId)
      : t("panel:team_a_session"),
  );
  const agent = agentName(useSessionAgent(sessionId));
  const close = () => useAppStore.getState().removeTagNotice(sessionId);

  // Not while somebody reads it or is about to click.
  const [held, setHeld] = useState(false);
  const noticeRef = useRef<HTMLElement>(null);
  useEffect(() => {
    if (held) return;
    const timer = setTimeout(
      () => useAppStore.getState().removeTagNotice(sessionId),
      SHOWN_MS,
    );
    return () => clearTimeout(timer);
  }, [held, notice, sessionId]);

  return (
    <Surface
      ref={noticeRef}
      level={3}
      className={styles.notice}
      onMouseEnter={() => setHeld(true)}
      onMouseLeave={() => setHeld(noticeRef.current?.contains(document.activeElement) ?? false)}
      onFocus={() => setHeld(true)}
      onBlur={() => setHeld(false)}
    >
      <button
        type="button"
        className={styles.open}
        onClick={() => {
          close();
          showClaudePlace(workspaceId, sessionId, { tag: text });
        }}
      >
        {by ? (
          <PersonDot name={by.name} color={by.color} />
        ) : (
          <SignDot sign="tagged" className={styles.sign} />
        )}
        <span className={styles.words}>
          <span className={styles.title}>
            {by
              ? t("panel:tagged_by", { name: by.name, session })
              : t("panel:tagged_by_claude", { session, agent })}
          </span>
          {text && <span className={styles.text}>{text}</span>}
        </span>
      </button>
      <Button
        variant="ghost"
        size="sm"
        icon={<Icon name="close" size={14} />}
        aria-label={t("common:close")}
        title={t("common:close")}
        onClick={close}
      />
    </Surface>
  );
}
