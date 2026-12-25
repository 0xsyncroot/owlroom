import { useTranslation } from "react-i18next";
import type { TeamMember } from "../../types/claudeTeam";
import { PersonDot } from "./PersonDot";
import styles from "./TeamDot.module.css";

export type Presence = "here" | "idle" | "off";

export const presenceOf = (member: Pick<TeamMember, "is_away" | "is_idle">): Presence =>
  member.is_away ? "off" : member.is_idle ? "idle" : "here";

/** One of the team, and whether they are there: each state has a shape of its
 *  own beside its colour. */
export function TeamDot({ member }: { member: TeamMember }) {
  const { t } = useTranslation("panel");
  const presence = presenceOf(member);
  const says = t(`person_${presence}`);
  return (
    <span className={styles.who} title={says}>
      <span className={styles.face}>
        <PersonDot
          name={member.name}
          color={member.color}
          emoji={member.emoji}
          away={member.is_away}
        />
      </span>
      <svg
        className={styles.presence}
        data-presence={presence}
        viewBox="0 0 10 10"
        role="img"
        aria-label={says}
      >
        {presence === "here" && <circle cx="5" cy="5" r="4" />}
        {presence === "idle" && <path d="M8.9 6.3A4.1 4.1 0 1 1 3.9 1.2a3.4 3.4 0 0 0 5 5.1Z" />}
        {presence === "off" && <circle cx="5" cy="5" r="3" />}
      </svg>
    </span>
  );
}
