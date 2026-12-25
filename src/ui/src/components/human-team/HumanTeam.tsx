import { memo, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { selectActiveSessionId, useAppStore } from "../../stores/useAppStore";
import type { TeamMember } from "../../types/claudeTeam";
import { anyPersonLabel } from "../claude-session/people";
import { OverviewRow, OverviewSection, useFew } from "../right-sidebar/overview/OverviewParts";
import { editPerson, mayEdit } from "./editPerson";
import { PersonSearch, usePeopleFound } from "./PersonSearch";
import { bySession, MANY } from "./team";
import { presenceOf, TeamDot } from "./TeamDot";
import { useTeam } from "./useTeam";
import styles from "../right-sidebar/overview/Overview.module.css";
import own from "./HumanTeam.module.css";

/** How many of a long list show before somebody asks for all. */
const FEW_OF_MANY = 8;

/** The people on the machine of the open session, and whether they are there:
 *  who is in that session first. `null` is this machine. */
export function HumanTeam({ connectionId }: { connectionId: string | null }) {
  const { t } = useTranslation(["panel", "chat"]);
  const team = useTeam(connectionId);
  const sessionId = useAppStore(selectActiveSessionId);
  const [query, setQuery] = useState("");
  const many = team.length >= MANY;
  const found = usePeopleFound(team, many ? query : "");
  const { here, elsewhere } = useMemo(() => bySession(found, sessionId), [found, sessionId]);
  const ordered = [...here, ...elsewhere];
  const { shown, more } = useFew(ordered, many ? ordered.slice(0, FEW_OF_MANY) : undefined);
  const heading = (first: TeamMember | undefined, label: string, count: number) =>
    many && first ? (
      <li className={own.group}>
        {label}
        <span>{count}</span>
      </li>
    ) : null;
  const person = (member: TeamMember) => (
    <Person
      key={member.id}
      member={member}
      editable={mayEdit(member, connectionId)}
    />
  );
  return (
    <OverviewSection
      title={t("panel:human_team")}
      count={team.length > 1 ? team.length : undefined}
      tools={
        many && (
          <PersonSearch value={query} onChange={setQuery} className={own.search} />
        )
      }
    >
      {heading(here[0], t("panel:team_here"), here.length)}
      {shown.slice(0, here.length).map(person)}
      {shown.length > here.length &&
        heading(elsewhere[0], t("panel:team_elsewhere"), elsewhere.length)}
      {shown.slice(here.length).map(person)}
      {more}
      {team.length > 0 && ordered.length === 0 && (
        <li className={styles.note} role="status">
          {t("chat:claude_sent_no_match")}
        </li>
      )}
      {!team.some((member) => !member.is_you) && (
        <li className={styles.note}>{t("panel:team_alone")}</li>
      )}
    </OverviewSection>
  );
}

interface PersonProps {
  member: TeamMember;
  editable: boolean;
}

const Person = memo(function Person({ member, editable }: PersonProps) {
  const { t } = useTranslation(["panel", "chat"]);
  const { t: tChat } = useTranslation("chat");
  const name = anyPersonLabel(tChat, member);
  return (
    <OverviewRow
      icon={<TeamDot member={member} />}
      title={`${name} · ${t(`panel:person_${presenceOf(member)}`)}`}
      value={member.is_you ? t("panel:team_you") : member.is_host ? t("panel:team_host") : null}
      action={
        editable
          ? { icon: "edit", label: t("panel:person_edit"), onClick: () => editPerson(member) }
          : undefined
      }
    >
      <span className={member.is_away ? `${styles.main} ${styles.dim}` : styles.main}>{name}</span>
    </OverviewRow>
  );
});
