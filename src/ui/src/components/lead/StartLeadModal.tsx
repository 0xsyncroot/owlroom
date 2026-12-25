import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { NEW_LEAD_DRAFT } from "../../stores/slices/claudeTeamSlice";
import { useAppStore } from "../../stores/useAppStore";
import type { TeamMember } from "../../types/claudeTeam";
import { anyPersonLabel } from "../claude-session/people";
import { PersonDot } from "../human-team/PersonDot";
import { PersonSearch, usePeopleFound } from "../human-team/PersonSearch";
import { isScopeOn } from "../human-team/remoteScopes";
import { MANY } from "../human-team/team";
import { useTeam } from "../human-team/useTeam";
import { Modal } from "../modals/Modal";
import shared from "../modals/shared.module.css";
import { shareThisMachine } from "../sidebar/workspaceActions";
import { Button, Switch } from "../ui";
import { leadPrompt, peopleToAsk } from "./leadPrompt";
import { askForLead, startLead, type LeadPlace } from "./startLead";
import styles from "./Lead.module.css";

function placeOf(data: Record<string, unknown>): LeadPlace | null {
  if (typeof data.workspaceId === "string") return { workspaceId: data.workspaceId };
  if (typeof data.repoId === "string") return { repoId: data.repoId };
  return null;
}

/** Who takes part and what there is to do. Claude gets both as its first
 *  message, which stands here word for word. */
export function StartLeadModal() {
  const { t } = useTranslation(["panel", "chat", "common"]);
  const { t: tChat } = useTranslation("chat");
  const data = useAppStore((s) => s.modalData);
  const closeModal = useAppStore((s) => s.closeModal);
  const place = placeOf(data);
  const project = useAppStore((s) => {
    if (!place) return "";
    const id =
      "repoId" in place
        ? place.repoId
        : s.workspaces.find((w) => w.id === place.workspaceId)?.repository_id;
    return s.repositories.find((r) => r.id === id)?.name ?? "";
  });
  const people = peopleToAsk(useTeam(null));
  const [query, setQuery] = useState("");
  const found = usePeopleFound(people, query);
  const draft = useAppStore((s) => s.leadDraft);
  const change = useAppStore((s) => s.updateLeadDraft);
  const machineShared = useAppStore((s) => s.localServerRunning);
  const alreadyOpen = useAppStore((s) => {
    if (!place) return false;
    if ("repoId" in place) return isScopeOn(s, { kind: "projects", id: place.repoId });
    const repoId = s.workspaces.find((w) => w.id === place.workspaceId)?.repository_id;
    return (
      isScopeOn(s, { kind: "workspaces", id: place.workspaceId }) ||
      (!!repoId && isScopeOn(s, { kind: "projects", id: repoId }))
    );
  });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(typeof data.error === "string" ? data.error : null);
  const [workId, previewId, remoteId, remoteTextId] = [useId(), useId(), useId(), useId()];
  const workRef = useRef<HTMLTextAreaElement>(null);
  useEffect(() => workRef.current?.focus(), []);

  // What a person does is where asking them starts.
  const choiceOf = (member: TeamMember) =>
    draft.people[member.id] ?? { asked: false, about: member.role };
  const asked = people.filter((member) => choiceOf(member).asked);
  const text = leadPrompt(
    t("panel:lead_people_heading"),
    asked.map((member) => ({ name: member.name, about: choiceOf(member).about })),
    draft.work,
  );
  const remote = draft.remote ?? asked.length > 0;
  // Who is asked has to be able to see the question.
  const unseen = asked.length > 0 && !alreadyOpen && !(remote && machineShared);

  const choose = (member: TeamMember, part: Partial<ReturnType<typeof choiceOf>>) =>
    change({ people: { ...draft.people, [member.id]: { ...choiceOf(member), ...part } } });

  if (!place) return null;

  const start = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    const inNewCopy = "repoId" in place;
    // A new copy may ask for its own things in a dialog.
    if (inNewCopy) closeModal();
    try {
      const started = await startLead({
        place,
        text,
        remote: remote && machineShared && !alreadyOpen,
      });
      if (!started) return;
      change(NEW_LEAD_DRAFT);
      if (!inNewCopy) closeModal();
    } catch (e) {
      console.error("[lead] did not start:", e);
      const problem = t("panel:lead_failed", { error: e instanceof Error ? e.message : String(e) });
      if (inNewCopy) askForLead(place, problem);
      else {
        setError(problem);
        setBusy(false);
      }
    }
  };

  return (
    <Modal
      title={project ? t("panel:lead_title_in", { project }) : t("panel:lead_title")}
      onClose={busy ? () => {} : closeModal}
      wide
    >
      <form
        className={styles.form}
        onSubmit={(e) => {
          e.preventDefault();
          void start();
        }}
      >
        <div className={styles.field}>
          <label htmlFor={workId} className={styles.label}>
            {t("panel:lead_work")}
          </label>
          <textarea
            id={workId}
            ref={workRef}
            className={styles.work}
            rows={5}
            value={draft.work}
            placeholder={t("panel:lead_work_hint")}
            onChange={(e) => change({ work: e.target.value })}
          />
        </div>

        <fieldset className={styles.field}>
          <legend className={styles.label}>{t("panel:lead_people")}</legend>
          {people.length === 0 ? (
            <p className={styles.note}>{t("panel:lead_nobody")}</p>
          ) : (
            <>
              {people.length >= MANY && <PersonSearch value={query} onChange={setQuery} />}
              {found.length === 0 && (
                <p className={styles.note} role="status">
                  {t("chat:claude_sent_no_match")}
                </p>
              )}
              <ul className={styles.people}>
                {found.map((member) => {
                  const { asked: on, about } = choiceOf(member);
                  const name = anyPersonLabel(tChat, member);
                  return (
                    <li key={member.id} className={styles.person}>
                      <label className={styles.who}>
                        <input
                          type="checkbox"
                          checked={on}
                          onChange={(e) => choose(member, { asked: e.target.checked })}
                        />
                        <PersonDot name={member.name} color={member.color} away={member.is_away} />
                        <span className={styles.name} title={name}>
                          {name}
                        </span>
                        {member.is_away && (
                          <span className={styles.away} title={t("panel:team_away_hint")}>
                            {t("panel:team_away")}
                          </span>
                        )}
                      </label>
                      {on && (
                        <input
                          type="text"
                          className={styles.about}
                          value={about}
                          aria-label={t("panel:lead_about", { name: member.name })}
                          placeholder={t("panel:lead_about_hint")}
                          onChange={(e) => choose(member, { about: e.target.value })}
                        />
                      )}
                    </li>
                  );
                })}
              </ul>
            </>
          )}
        </fieldset>

        {!alreadyOpen && (
          <div className={styles.field}>
            <div className={styles.remote}>
              <label htmlFor={remoteId}>{t("panel:lead_remote")}</label>
              <Switch
                id={remoteId}
                checked={remote && machineShared}
                disabled={!machineShared}
                onChange={(on) => change({ remote: on })}
              />
            </div>
            {machineShared ? (
              <p id={remoteTextId} className={styles.note}>
                {t("chat:claude_private")} {t("panel:remote_scope_claude_sees")}
              </p>
            ) : (
              <div className={styles.machineOff}>
                <p className={styles.note}>{t("chat:remote_machine_off")}</p>
                <Button size="sm" onClick={() => void shareThisMachine()}>
                  {t("chat:remote_machine_on")}
                </Button>
              </div>
            )}
          </div>
        )}
        {unseen && (
          <p className={styles.warning} role="status">
            {t("panel:lead_unseen")}
          </p>
        )}

        {text && (
          <div className={styles.field}>
            <span id={previewId} className={styles.label}>
              {t("panel:lead_first_message")}
            </span>
            <div className={styles.preview} role="region" aria-labelledby={previewId} tabIndex={0}>
              {text}
            </div>
          </div>
        )}

        {error && (
          <p className={shared.error} role="alert">
            {error}
          </p>
        )}
        <div className={styles.actions}>
          <Button type="button" onClick={closeModal} disabled={busy}>
            {t("common:cancel")}
          </Button>
          <Button type="submit" variant="primary" disabled={busy} aria-busy={busy}>
            {t("panel:lead_start")}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
