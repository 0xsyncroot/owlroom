import { useId } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeSessionEntry, SessionViewer } from "../../types/claudeSession";
import { formatTime } from "../scheduler/calendarFormat";
import { Surface } from "../ui";
import { PersonDot } from "../human-team/PersonDot";
import { anyPersonLabel, otherViewers, ownViewerId } from "./people";
import { useTypingNow } from "./useTypingNow";
import styles from "./ClaudeSessionHeader.module.css";

const NAMES_SHOWN = 2;
const NO_ONE: string[] = [];

interface CompanyProps {
  session: ClaudeSessionEntry;
  /** Someone with a smaller window decides how big the terminal is. */
  cramped: boolean;
  /** The chat itself shows who sent what. */
  showLast: boolean;
  /** Null when there is nothing to open. */
  onShowSent: (() => void) | null;
}

/** Who else is here, and the one thing about them that matters now. */
export function Company({ session, cramped, showLast, onShowSent }: CompanyProps) {
  const { t, i18n } = useTranslation("chat");
  const ownId = useAppStore((s) => ownViewerId(s, session));
  const typing = useTypingNow(session.typing ?? NO_ONE);
  const others = otherViewers(session, ownId);
  if (others.length === 0) return null;

  const last = session.last_send;
  const time = last && formatTime(last.at_ms, i18n.language);
  const lastSent =
    last &&
    (last.viewer.id === ownId
      ? t("claude_last_sent_you", { time })
      : t("claude_last_sent", {
          name: last.viewer.name.trim() || t("claude_unknown_person"),
          time,
        }));
  const typists = others.filter((viewer) => typing.includes(viewer.id)).map((v) => v.name);
  // These share one place: the first that is true.
  const activity =
    typists.length > 0
      ? t("claude_typing", { names: typists.join(", ") })
      : cramped
        ? t("claude_size_note")
        : showLast && lastSent;

  return (
    <div className={styles.company}>
      {activity &&
        (activity === lastSent && onShowSent ? (
          <button type="button" className={styles.lastSent} title={activity} onClick={onShowSent}>
            {activity}
          </button>
        ) : (
          <span className={styles.activity} title={activity}>
            {activity}
          </span>
        ))}
      <People others={others} lastSent={lastSent} />
    </div>
  );
}

/** The first few names; everyone on hover and focus. */
function People({ others, lastSent }: { others: SessionViewer[]; lastSent: string | null }) {
  const { t } = useTranslation("chat");
  const listId = useId();
  const names = others.map((viewer) => anyPersonLabel(t, viewer));
  const hidden = names.length - NAMES_SHOWN;
  return (
    <div className={styles.people}>
      <button
        type="button"
        className={styles.peopleButton}
        aria-label={t("claude_people", { names: names.join(", ") })}
        aria-describedby={lastSent ? listId : undefined}
      >
        {others.slice(0, NAMES_SHOWN).map((viewer, i) => (
          <span key={viewer.id} className={styles.person}>
            <PersonDot name={viewer.name} color={viewer.color} emoji={viewer.emoji} size={16} />
            <span className={styles.peopleNames}>{names[i]}</span>
          </span>
        ))}
        {hidden > 0 && <span className={styles.peopleMore}>+{hidden}</span>}
      </button>
      <Surface level={3} className={styles.peopleList}>
        <ul>
          {others.map((viewer, i) => (
            <li key={viewer.id}>{names[i]}</li>
          ))}
        </ul>
        {lastSent && (
          <span id={listId} className={styles.peopleLast}>
            {lastSent}
          </span>
        )}
      </Surface>
    </div>
  );
}
