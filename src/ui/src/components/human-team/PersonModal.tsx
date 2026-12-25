import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { setCoworkIdentity } from "../../services/tauri/claudeSession";
import { renameTeamMember } from "../../services/tauri/claudeTeam";
import { useAppStore } from "../../stores/useAppStore";
import { cleanPersonText, personLabel } from "../claude-session/people";
import { Modal } from "../modals/Modal";
import shared from "../modals/shared.module.css";
import { Button } from "../ui";
import { cx } from "../ui/cx";
import { EMOJIS, lastEmoji, type PersonModalData } from "./editPerson";
import { PersonDot } from "./PersonDot";
import styles from "./PersonModal.module.css";

const MAX_LENGTH = 40;

/** The name, role and emoji of this person, or of somebody who joined. */
export function PersonModal() {
  const { t } = useTranslation(["panel", "modals", "common"]);
  const id = useId();
  const closeModal = useAppStore((s) => s.closeModal);
  const { member } = useAppStore((s) => s.modalData) as unknown as PersonModalData;
  const own = useAppStore((s) => s.coworkIdentity);
  const [name, setName] = useState(() => {
    const ownName = member.is_you ? own?.name || own?.machine_name : null;
    // "Mai 2" is Mai, who came second.
    return ownName && member.name.replace(/ \d+$/, "") === ownName ? ownName : member.name;
  });
  const [role, setRole] = useState(member.role);
  const [emoji, setEmoji] = useState(member.emoji ?? "");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const shown = { name: cleanPersonText(name) || member.name, role: cleanPersonText(role) };
  const isListed = (EMOJIS as readonly string[]).includes(emoji);

  const save = async () => {
    setSaving(true);
    setError(null);
    const cleanName = cleanPersonText(name);
    try {
      if (member.is_you) {
        const me = await setCoworkIdentity(cleanName, shown.role, emoji);
        if (me) useAppStore.getState().setCoworkIdentity(me);
      } else {
        await renameTeamMember(member.id, { name: cleanName, role: shown.role, emoji });
      }
      closeModal();
    } catch (e) {
      setError(t("panel:person_not_saved", { error: e instanceof Error ? e.message : String(e) }));
      setSaving(false);
    }
  };

  const text = { className: shared.input, maxLength: MAX_LENGTH, autoComplete: "off", spellCheck: false };
  const choice = (value: string) => ({
    type: "button" as const,
    className: styles.choice,
    "aria-pressed": emoji === value,
    onClick: () => setEmoji(value),
  });

  return (
    <Modal
      title={member.is_you ? t("panel:person_title_you") : t("panel:person_title", { name: member.name })}
      onClose={closeModal}
    >
      <form
        className={styles.form}
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <p className={styles.preview}>
          <PersonDot name={shown.name} color={member.color} emoji={emoji} />
          <span className={styles.previewName}>{personLabel(shown)}</span>
        </p>
        <div className={styles.names}>
          <div className={styles.field}>
            <label htmlFor={`${id}-name`}>{t("panel:person_name")}</label>
            <input
              {...text}
              id={`${id}-name`}
              value={name}
              autoFocus
              onChange={(e) => setName(e.target.value)}
              aria-describedby={`${id}-about`}
            />
          </div>
          <div className={styles.field}>
            <label htmlFor={`${id}-role`}>{t("panel:person_role")}</label>
            <input
              {...text}
              id={`${id}-role`}
              value={role}
              placeholder={t("modals:cowork_role_placeholder")}
              onChange={(e) => setRole(e.target.value)}
            />
          </div>
        </div>
        <div className={styles.field} role="group" aria-labelledby={`${id}-emoji`}>
          <span id={`${id}-emoji`}>{t("panel:person_emoji")}</span>
          <div className={styles.choices}>
            <button {...choice("")} className={cx(styles.choice, styles.none)}>
              {t("panel:person_no_emoji")}
            </button>
            {EMOJIS.map((one) => (
              <button key={one} {...choice(one)} aria-label={one}>
                {one}
              </button>
            ))}
            <input
              className={cx(shared.input, styles.other)}
              value={isListed ? "" : emoji}
              aria-label={t("panel:person_other_emoji")}
              title={t("panel:person_other_emoji")}
              placeholder="…"
              onChange={(e) => setEmoji(lastEmoji(e.target.value))}
            />
          </div>
        </div>
        <p id={`${id}-about`} className={styles.note}>
          {member.is_you ? t("panel:person_about_you") : t("panel:person_about")}
        </p>
        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}
        <div className={styles.actions}>
          <Button onClick={closeModal}>{t("common:cancel")}</Button>
          <Button type="submit" variant="primary" disabled={saving}>
            {t("common:save")}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
