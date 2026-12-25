import { useTranslation } from "react-i18next";
import type { TeamMember } from "../../types/claudeTeam";
import pickerStyles from "../chat/FileMentionPicker.module.css";
import { foldText } from "../claude-session/sentPrompts";
import { PersonDot } from "../human-team/PersonDot";
import styles from "./People.module.css";

/** Who can be tagged with what was typed after "@": first the names that begin
 *  with it, then those who see this session, who is away after the others. */
export function matchPeople(
  team: readonly TeamMember[],
  sessionId: string,
  query: string | null,
): TeamMember[] {
  // Alone there is nobody to ask.
  if (query === null || team.every((member) => member.is_you)) return [];
  const wanted = foldText(query);
  const rank = ({ name, role, is_host, is_you, is_away, sessions }: TeamMember): number | null => {
    const plain = foldText(name);
    const begins = plain.split(/\s+/).some((word) => word.startsWith(wanted)) || plain.startsWith(wanted);
    const byName = begins ? 0 : plain.includes(wanted) ? 1 : foldText(role).includes(wanted) ? 2 : null;
    if (byName === null) return null;
    const here = is_host || sessions.some((place) => place.chat_session_id === sessionId);
    return byName * 8 + (is_away ? 4 : here ? 0 : 2) + (is_you ? 1 : 0);
  };
  return team
    .flatMap((member) => {
      const at = member.name ? rank(member) : null;
      return at === null ? [] : [{ member, at }];
    })
    .sort((a, b) => a.at - b.at)
    .map(({ member }) => member);
}

/** The people in the list behind "@", before the files. */
export function PeopleOptions({
  people,
  selectedIndex,
  dividerAfter,
  onSelect,
  onHover,
}: {
  people: TeamMember[];
  selectedIndex: number;
  dividerAfter: boolean;
  onSelect: (person: TeamMember) => void;
  onHover: (index: number) => void;
}) {
  const { t } = useTranslation("panel");
  return (
    <>
      {people.map((person, i) => (
        <div
          key={person.id}
          role="option"
          aria-selected={i === selectedIndex}
          className={`${pickerStyles.item} ${styles.person} ${i === selectedIndex ? pickerStyles.itemSelected : ""}`}
          onClick={() => onSelect(person)}
          onMouseEnter={() => onHover(i)}
        >
          <PersonDot name={person.name} color={person.color} size={20} away={person.is_away} />
          <span className={styles.name}>{person.name}</span>
          <span className={styles.role}>{person.role}</span>
          {person.is_away && (
            <span className={styles.away} title={t("team_away_hint")}>
              {t("team_away")}
            </span>
          )}
        </div>
      ))}
      {dividerAfter && <div className={styles.divider} role="presentation" />}
    </>
  );
}
