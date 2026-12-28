import { memo, useLayoutEffect, useRef, useState, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { useCopyToClipboard } from "../../hooks/useCopyToClipboard";
import type { Activity } from "../../types/claudeActivity";
import { PersonDot } from "../human-team/PersonDot";
import { Icon } from "../ui";
import { shortPairing } from "./activityLog";
import { activityName, activityVerb } from "./activityWords";
import styles from "./ActivityPanel.module.css";

interface ActivityRowProps {
  entry: Activity;
  time: string;
  fullTime: string;
  /** Where the host is: "at this computer". */
  hostPlace: string;
  /** Which session it was, when the list shows several. */
  session: string | null;
  expanded: boolean;
  onToggle: (id: string) => void;
  /** Null when it has no place in the conversation. */
  onShow: ((entry: Activity) => void) | null;
}

export const ActivityRow = memo(function ActivityRow({
  entry,
  time,
  fullTime,
  hostPlace,
  session,
  expanded,
  onToggle,
  onShow,
}: ActivityRowProps) {
  const { t } = useTranslation(["panel", "chat"]);
  const { copied, copy } = useCopyToClipboard();
  const textRef = useRef<HTMLParagraphElement>(null);
  const [long, setLong] = useState(false);
  useLayoutEffect(() => {
    const text = textRef.current;
    if (text && !expanded) setLong(text.scrollHeight > text.clientHeight + 1);
  }, [entry.text, expanded]);

  const { who } = entry;
  const name = activityName(t, entry);
  const verb = activityVerb(t, entry);
  const pairing = shortPairing(entry);
  const copyLabel = copied ? t("chat:message_copied") : t("chat:message_copy");
  const showOnClick =
    onShow &&
    ((e: MouseEvent) => {
      // Not when a button was meant, or text was marked.
      if ((e.target as HTMLElement).closest("button") || getSelection()?.toString()) return;
      onShow(entry);
    });
  return (
    <li
      className={styles.row}
      data-kind={entry.kind}
      data-opens={onShow ? true : undefined}
      onClick={showOnClick ?? undefined}
    >
      <PersonDot name={who?.name ?? ""} color={who?.color} className={styles.dot} />
      <div className={styles.rowBody}>
        <div className={styles.meta}>
          <span className={styles.who}>
            {session !== null && <span className={styles.session} title={session}>
                {session}
              </span>}
            <span className={styles.name}>{name}</span>
            {verb && <span className={styles.verb}>{verb}</span>}
            {who?.from_host && <span className={styles.verb}>{hostPlace}</span>}
            {pairing && (
              <span
                className={styles.pairing}
                title={t("panel:activity_pairing", { pairing: entry.pairing })}
              >
                {pairing}
              </span>
            )}
          </span>
          <span className={styles.actions}>
            {onShow && (
              <button
                type="button"
                className={styles.action}
                aria-label={t("panel:activity_show")}
                title={t("panel:activity_show")}
                onClick={() => onShow(entry)}
              >
                <Icon name="arrow-up-right" size={14} />
              </button>
            )}
            {entry.text && (
              <button
                type="button"
                className={styles.action}
                aria-label={copyLabel}
                title={copyLabel}
                onClick={() => void copy(entry.text)}
              >
                <Icon name={copied ? "check" : "copy"} size={14} />
              </button>
            )}
          </span>
          <time
            className={styles.time}
            dateTime={new Date(entry.at_ms).toISOString()}
            title={fullTime}
          >
            {time}
          </time>
        </div>
        {/* Who was tagged stands in the first line. */}
        {entry.detail && entry.kind !== "tag" && <div className={styles.detail}>{entry.detail}</div>}
        {entry.text && (
          <p ref={textRef} className={styles.text} data-expanded={expanded || undefined}>
            {entry.text}
          </p>
        )}
        {(long || expanded) && (
          <button
            type="button"
            className={styles.more}
            aria-expanded={expanded}
            onClick={() => onToggle(entry.id)}
          >
            {expanded ? t("chat:agent_result_show_less") : t("chat:claude_sent_show_more")}
          </button>
        )}
      </div>
    </li>
  );
});
