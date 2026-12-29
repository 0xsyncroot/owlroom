import { useId, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import type { TeamMember } from "../../types/claudeTeam";
import { anyPersonLabel } from "../claude-session/people";
import { PersonSearch, usePeopleFound } from "../human-team/PersonSearch";
import { isScopeOn, setScopeRemote } from "../human-team/remoteScopes";
import { MANY } from "../human-team/team";
import { presenceOf, TeamDot } from "../human-team/TeamDot";
import { shareThisMachine } from "../sidebar/workspaceActions";
import { Button, Icon, ToggleChip } from "../ui";
import { askPerson, isAsked, peopleToAsk } from "./leadTemplate";
import styles from "./Lead.module.css";

interface LeadPeopleProps {
  workspaceId: string;
  team: readonly TeamMember[];
  /** The message box, whose text says whom to ask. */
  text: string;
  setText: (text: string) => void;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
}

/** Above the first message of a lead: choose who can help, and the message
 *  tells Claude to tag them. Nobody has to be chosen. */
export function LeadPeople({ workspaceId, team, text, setText, textareaRef }: LeadPeopleProps) {
  const { t } = useTranslation(["panel", "chat"]);
  const { t: tChat } = useTranslation("chat");
  const labelId = useId();
  const people = peopleToAsk(team);
  const [query, setQuery] = useState("");
  const many = people.length >= MANY;
  const found = usePeopleFound(people, many ? query : "");
  const machineShared = useAppStore((s) => s.localServerRunning);
  const theySee = useAppStore((s) => {
    const project = s.workspaces.find((w) => w.id === workspaceId)?.repository_id;
    return (
      isScopeOn(s, { kind: "workspaces", id: workspaceId }) ||
      (!!project && isScopeOn(s, { kind: "projects", id: project }))
    );
  });

  if (people.length === 0) return <p className={styles.nobody}>{t("panel:lead_nobody")}</p>;

  const choose = (person: TeamMember, on: boolean) => {
    const next = askPerson(text, person, on);
    setText(next);
    const box = textareaRef.current;
    if (!box) return;
    // What was marked or being written stays so: the lines come after it.
    let same = 0;
    while (same < text.length && text[same] === next[same]) same += 1;
    const moved = (at: number) => (at <= same ? at : Math.max(same, at + next.length - text.length));
    const [from, to] = [moved(box.selectionStart), moved(box.selectionEnd)];
    requestAnimationFrame(() => textareaRef.current?.setSelectionRange(from, to));
  };

  return (
    <div className={styles.ask}>
      <div className={styles.askRow} role="group" aria-labelledby={labelId}>
        <span id={labelId} className={styles.askLabel}>
          {t("panel:lead_people")}
        </span>
        {many && <PersonSearch value={query} onChange={setQuery} className={styles.askSearch} />}
        {found.map((person) => (
          <ToggleChip
            key={person.id}
            pressed={isAsked(text, person)}
            onPressedChange={(on) => choose(person, on)}
            // The keyboard stays in the message box.
            onMouseDown={(e) => e.preventDefault()}
            icon={<TeamDot member={person} />}
            title={t(`panel:person_${presenceOf(person)}`)}
          >
            {anyPersonLabel(tChat, person)}
            <Icon name={isAsked(text, person) ? "check" : "add"} size={14} />
          </ToggleChip>
        ))}
        {found.length === 0 && (
          <span className={styles.askLabel} role="status">
            {t("chat:claude_sent_no_match")}
          </span>
        )}
      </div>
      {!theySee && people.some((person) => isAsked(text, person)) && (
        <div className={styles.unseen} role="status">
          <span>{t("panel:lead_unseen")}</span>
          <Button
            size="sm"
            onClick={() =>
              void (machineShared
                ? setScopeRemote({ kind: "workspaces", id: workspaceId }, true)
                : shareThisMachine())
            }
          >
            {t(machineShared ? "panel:lead_remote" : "chat:remote_machine_on")}
          </Button>
        </div>
      )}
    </div>
  );
}
