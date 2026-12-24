import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { getCoworkIdentity, setCoworkIdentity } from "../../services/tauri/claudeSession";
import { useAppStore } from "../../stores/useAppStore";
import type { CoworkIdentity } from "../../types/claudeSession";
import styles from "../modals/RemoteConnectForm.module.css";
import shared from "../modals/shared.module.css";
import { cleanPersonText, personLabel } from "./people";

const MAX_LENGTH = 40;

interface CoworkIdentityDraft {
  /** Null until the saved name is known. */
  name: string | null;
  role: string;
  machineName: string;
  setName: (name: string) => void;
  setRole: (role: string) => void;
  /** Keep the name for this and later connections. */
  save: () => Promise<void>;
}

/** The name and role others see, for a form that connects to a machine. */
export function useCoworkIdentityDraft(): CoworkIdentityDraft {
  const [saved, setSaved] = useState<CoworkIdentity | null>(
    () => useAppStore.getState().coworkIdentity,
  );
  const [name, setName] = useState<string | null>(null);
  const [role, setRole] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    getCoworkIdentity()
      .then((identity) => {
        if (identity && !cancelled) setSaved(identity);
      })
      .catch((error) => console.error("Failed to load the name others see:", error));
    return () => {
      cancelled = true;
    };
  }, []);

  const shownName = name ?? (saved ? saved.name || saved.machine_name : null);
  const shownRole = role ?? saved?.role ?? "";
  const machineName = saved?.machine_name ?? "";

  const save = async () => {
    if (name === null && role === null) return;
    try {
      const identity = await setCoworkIdentity(
        cleanPersonText(shownName ?? "") || machineName,
        cleanPersonText(shownRole),
      );
      if (identity) useAppStore.getState().setCoworkIdentity(identity);
    } catch (error) {
      // Not worth giving up the connection for: the machine's name shows.
      console.error("Failed to save the name others see:", error);
    }
  };

  return { name: shownName, role: shownRole, machineName, setName, setRole, save };
}

/** Name and role, with a line that shows the result. */
export function CoworkIdentityFields({ draft }: { draft: CoworkIdentityDraft }) {
  const { t } = useTranslation("modals");
  const id = useId();
  const name = cleanPersonText(draft.name ?? "") || draft.machineName;
  const person = personLabel({ name, role: cleanPersonText(draft.role) });
  const field = {
    className: shared.input,
    maxLength: MAX_LENGTH,
    autoComplete: "off",
    spellCheck: false,
    "aria-describedby": `${id}-preview`,
  };

  return (
    <div className={styles.person}>
      {/* Holds its line while the name loads. */}
      <div id={`${id}-preview`} className={styles.hint}>
        {name ? t("cowork_preview", { person }) : "\u00a0"}
      </div>
      <div className={styles.field}>
        <label className={styles.label} htmlFor={`${id}-name`}>
          {t("cowork_name_label")}
        </label>
        <input
          {...field}
          id={`${id}-name`}
          value={draft.name ?? ""}
          placeholder={draft.machineName}
          // Typing replaces the suggested name.
          onFocus={(e) => e.currentTarget.select()}
          onChange={(e) => draft.setName(e.target.value)}
        />
      </div>
      <div className={styles.field}>
        <label className={styles.label} htmlFor={`${id}-role`}>
          {t("cowork_role_label")}
        </label>
        <input
          {...field}
          id={`${id}-role`}
          value={draft.role}
          placeholder={t("cowork_role_placeholder")}
          onChange={(e) => draft.setRole(e.target.value)}
        />
      </div>
    </div>
  );
}
