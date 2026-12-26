import { useTranslation } from "react-i18next";
import type { ClaudeDeliveryEntry, ClaudeDeliveryState } from "../../types/claudeChat";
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
  return (
    <div className={styles.delivery} role="note" data-state={state}>
      <Icon name={ICONS[state]} size={14} />
      <div className={styles.deliveryText}>
        <span className={styles.deliveryWho}>
          {entry.session ? <SessionLink name={entry.session} /> : t("delivery_other_session")}
        </span>
        <span>{t(`delivery_${state}`)}</span>
        {entry.text && <span className={styles.deliveryWords}>{entry.text}</span>}
      </div>
    </div>
  );
}
