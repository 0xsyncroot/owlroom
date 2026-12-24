import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { usePacedStore } from "../../hooks/usePacedStore";
import { anyPersonLabel } from "../claude-session/people";
import { SignDot } from "../sessions/SessionDot";
import { Icon } from "../ui";
import { cx } from "../ui/cx";
import { PersonDot } from "./PersonDot";
import { peopleOf, waitingKey } from "./waitingFor";
import styles from "./SessionMarks.module.css";

function useWaitingFor(ids: readonly string[]) {
  const key = usePacedStore((s) => waitingKey(s, ids));
  return useMemo(() => peopleOf(key), [key]);
}

function idsOf(sessionIds: string): string[] {
  return sessionIds ? sessionIds.split(",") : [];
}

/** The people a session waits for, as dots. Everybody who sees the session
 *  sees them. */
export function WaitingFor({
  sessionIds,
  max = 2,
  named = false,
  className,
}: {
  /** With commas between them. */
  sessionIds: string;
  /** More than these are only counted. */
  max?: number;
  /** With a clock, and the name of a single person: beside other people's
   *  names a dot alone would seem to belong to them. */
  named?: boolean;
  className?: string;
}) {
  const { t } = useTranslation(["panel", "chat"]);
  const { t: tChat } = useTranslation("chat");
  const people = useWaitingFor(useMemo(() => idsOf(sessionIds), [sessionIds]));
  if (people.length === 0) return null;
  const label = t("panel:waiting_for", {
    people: people.map((person) => anyPersonLabel(tChat, person)).join(", "),
  });
  const shown = people.length > max + 1 ? people.slice(0, max) : people;
  return (
    <span className={cx(styles.people, named && styles.named, className)} role="img" aria-label={label} title={label}>
      {named && <Icon name="clock" size={14} className={styles.clock} />}
      {shown.map((person) => (
        <PersonDot
          key={`${person.name}\n${person.role}`}
          name={person.name}
          color={person.color}
          size={16}
        />
      ))}
      {named && people.length === 1 && (
        <span className={styles.name}>{people[0].name || tChat("claude_unknown_person")}</span>
      )}
      {shown.length < people.length && (
        <span className={styles.more}>+{people.length - shown.length}</span>
      )}
    </span>
  );
}

function Tagged() {
  const { t } = useTranslation("panel");
  const label = t("tagged_here");
  return <SignDot sign="tagged" label={label} />;
}

/** On a session's row: this person is tagged there, and who it waits for.
 *  A folded row also stands for the sessions inside. */
export function SessionMarks({ sessionIds }: { sessionIds: string }) {
  const ids = useMemo(() => idsOf(sessionIds), [sessionIds]);
  const tagged = usePacedStore((s) => ids.some((id) => id in s.claudeTagged));
  const waiting = usePacedStore((s) => ids.some((id) => !!s.claudeSessions[id]?.waiting_for?.length));
  if (!tagged && !waiting) return null;
  return (
    <span className={styles.marks}>
      {tagged && <Tagged />}
      <WaitingFor sessionIds={sessionIds} />
    </span>
  );
}

/** On a project's row: its sessions are all open to others. */
export function ProjectMarks({ repoId }: { repoId: string }) {
  const { t } = useTranslation("panel");
  const shared = usePacedStore(
    (s) => s.localServerRunning && !!s.remoteScopes?.projects.includes(repoId),
  );
  if (!shared) return null;
  const label = t("project_remote_on");
  return (
    <span className={styles.scope} title={label}>
      <Icon name="remote" size={14} label={label} />
    </span>
  );
}
