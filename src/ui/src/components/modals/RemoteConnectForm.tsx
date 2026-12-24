import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import {
  CoworkIdentityFields,
  useCoworkIdentityDraft,
} from "../claude-session/CoworkIdentityFields";
import { Button } from "../ui";
import shared from "./shared.module.css";
import styles from "./RemoteConnectForm.module.css";

interface RemoteConnectFormProps {
  /** The connection string or token the other machine shows. */
  secretLabel: string;
  secretPlaceholder?: string;
  secretHint: string;
  confirmLabel: string;
  /** Gets the trimmed secret. Throws what to tell the person. */
  onConnect: (secret: string) => Promise<void>;
}

/** What both ways of connecting to a machine ask for. */
export function RemoteConnectForm({
  secretLabel,
  secretPlaceholder,
  secretHint,
  confirmLabel,
  onConnect,
}: RemoteConnectFormProps) {
  const { t } = useTranslation("modals");
  const { t: tCommon } = useTranslation("common");
  const closeModal = useAppStore((s) => s.closeModal);
  const [secret, setSecret] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const identity = useCoworkIdentityDraft();
  const id = useId();
  const ready = secret.trim() !== "" && !loading;

  const submit = async () => {
    if (!ready) return;
    setLoading(true);
    setError(null);
    try {
      // Rust introduces us with the saved name.
      await identity.save();
      await onConnect(secret.trim());
      closeModal();
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  return (
    <form
      className={styles.form}
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <div className={styles.field}>
        <label className={styles.label} htmlFor={id}>
          {secretLabel}
        </label>
        <input
          id={id}
          className={shared.input}
          value={secret}
          onChange={(e) => setSecret(e.target.value)}
          placeholder={secretPlaceholder}
          aria-describedby={`${id}-hint`}
          autoFocus
          spellCheck={false}
          autoComplete="off"
        />
        <div id={`${id}-hint`} className={styles.hint}>
          {secretHint}
        </div>
      </div>
      <CoworkIdentityFields draft={identity} />
      {error && (
        <div role="alert" className={styles.error}>
          {error}
        </div>
      )}
      <div className={styles.actions}>
        <Button onClick={closeModal}>{tCommon("cancel")}</Button>
        <Button variant="primary" type="submit" disabled={!ready}>
          {loading ? t("add_remote_connecting") : confirmLabel}
        </Button>
      </div>
    </form>
  );
}
