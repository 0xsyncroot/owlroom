import { memo, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { usePacedStore } from "../../hooks/usePacedStore";
import { selectActiveSessionId, useAppStore } from "../../stores/useAppStore";
import type { TeamMember } from "../../types/claudeTeam";
import { anyPersonLabel } from "../claude-session/people";
import { OverviewRow, OverviewSection, useFew } from "../right-sidebar/overview/OverviewParts";
import { openSession } from "../sessions/sessionActions";
import { Icon } from "../ui";
import { editPerson, mayEdit } from "./editPerson";
import { PersonDot } from "./PersonDot";
import { PersonSearch, usePeopleFound } from "./PersonSearch";
import { bySession, MANY, placeRows, type PlaceRow } from "./team";
import { useTeam } from "./useTeam";
import styles from "../right-sidebar/overview/Overview.module.css";
import own from "./HumanTeam.module.css";

/** How many of a long list show before somebody asks for all. */
const FEW_OF_MANY = 8;

/** The people on the machine of the open session, and what they look at: who
 *  is in that session first. `null` is this machine. */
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
  const person = (member: TeamMember, isHere: boolean) => (
    <Person
      key={member.id}
      member={member}
      hereIn={many && isHere ? sessionId : null}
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
      {shown.slice(0, here.length).map((member) => person(member, true))}
      {shown.length > here.length &&
        heading(elsewhere[0], t("panel:team_elsewhere"), elsewhere.length)}
      {shown.slice(here.length).map((member) => person(member, false))}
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
  /** The session whose heading they stand under: it needs no row. */
  hereIn: string | null;
  editable: boolean;
}

const Person = memo(function Person({ member, hereIn, editable }: PersonProps) {
  const { t } = useTranslation(["panel", "chat"]);
  const { t: tChat } = useTranslation("chat");
  // As text, so that a change somewhere else draws nothing here.
  const rows = usePacedStore((s) =>
    JSON.stringify(
      placeRows(
        s,
        member.sessions.filter((place) => place.chat_session_id !== hereIn),
      ),
    ),
  );
  const places = useMemo(() => JSON.parse(rows) as PlaceRow[], [rows]);
  const { shown, more } = useFew(places);
  const name = anyPersonLabel(tChat, member);
  const types = member.sessions.some(
    (place) => place.chat_session_id === hereIn && place.state === "typing",
  );
  const about = member.is_away
    ? t("panel:team_away")
    : member.is_you
      ? t("panel:team_you")
      : types
        ? t("panel:team_typing")
        : member.is_host
          ? t("panel:team_host")
          : null;
  return (
    <>
      <OverviewRow
        icon={<PersonDot name={member.name} color={member.color} size={20} away={member.is_away} />}
        title={member.is_away ? `${name} · ${t("panel:team_away_hint")}` : name}
        value={about}
        action={
          editable
            ? { icon: "edit", label: t("panel:person_edit"), onClick: () => editPerson(member) }
            : undefined
        }
      >
        <span className={member.is_away ? `${styles.main} ${styles.dim}` : styles.main}>{name}</span>
      </OverviewRow>
      {member.sessions.length === 0 && !member.is_you && !member.is_away && (
        <OverviewRow inset icon={null}>
          <span className={styles.dim}>{t("panel:team_no_session")}</span>
        </OverviewRow>
      )}
      {shown.map((place) => {
        const session = place.name ?? t("panel:team_a_session");
        const state = place.typing ? t("panel:team_typing") : t("panel:team_looking");
        return (
          <OverviewRow
            key={place.sessionId}
            inset
            icon={<Icon name={place.typing ? "edit" : "chat"} size={14} />}
            title={[session, place.project, state].filter(Boolean).join(" · ")}
            onClick={
              place.name === null
                ? undefined
                : () => openSession(place.workspaceId, place.sessionId)
            }
            value={<span className={styles.valueText}>{place.typing ? state : place.project}</span>}
          >
            <span className={styles.main}>{session}</span>
          </OverviewRow>
        );
      })}
      {more}
    </>
  );
});
