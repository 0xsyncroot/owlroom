import { useTranslation } from "react-i18next";
import type { ClaudeDeliveryEntry, ClaudeDeliveryState, ClaudeIdleEntry } from "../../types/claudeChat";
import { Icon, type IconName } from "../ui";
import { SessionLink } from "./SessionLink";
import styles from "./Turn.module.css";

const ICONS: Record<ClaudeDeliveryState, IconName> = {
  held: "clock",
  released: "check",
  denied: "warning",
  lost: "warning",
  asks: "mail",
};

/** What became of a message between this session and another one. Claude Code
 *  holds it for a person when the two may do different things without asking. */
export function DeliveryNote({ entry }: { entry: ClaudeDeliveryEntry }) {
  const { t } = useTranslation("chat");
  // A newer machine may know more of them.
  const state = entry.state in ICONS ? entry.state : "lost";
  return <SessionNote icon={ICONS[state]} {...entry} says={t(`delivery_${state}`)} />;
}

/** Another session is done with its turn. Claude Code tells Claude, who had
 *  asked for it; for a person there is nothing to do. */
export function IdleNote({ entry }: { entry: ClaudeIdleEntry }) {
  const { t } = useTranslation("chat");
  return (
    <SessionNote
      icon={entry.done ? "check" : "clock"}
      {...entry}
      says={t(entry.done ? "idle_done" : "idle_unknown")}
    />
  );
}

/** A line of Claude Code about another session. */
function SessionNote({
  icon,
  session,
  says,
  text,
}: {
  icon: IconName;
  session: string;
  says: string;
  text: string;
}) {
  const { t } = useTranslation("chat");
  return (
    <div className={styles.delivery} role="note">
      <Icon name={icon} size={14} />
      <div className={styles.deliveryText}>
        <span className={styles.deliveryWho}>
          {session ? <SessionLink name={session} /> : t("delivery_other_session")}
        </span>
        <span>{says}</span>
        {text && <span className={styles.deliveryWords}>{text}</span>}
      </div>
    </div>
  );
}
