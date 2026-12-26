import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import {
  saveClaudeApiKey,
  type SaveClaudeKeyReply,
  type SavedClaudeKey,
} from "../../services/tauri/claudeSignIn";
import { useAppStore } from "../../stores/useAppStore";
import settings from "../settings/Settings.module.css";
import { Button, LoadingLabel } from "../ui";
import { isOtherAddress, isUnencrypted, startsLikeWeb } from "./apiAddress";
import styles from "./ApiKeyForm.module.css";

interface ApiKeyFormProps {
  /** The key this one takes the place of. Its address is filled in. */
  saved: SavedClaudeKey | null;
  /** Sessions use the new key at once. Without it, what is in use stays. */
  turnOn: boolean;
  submitLabel: string;
  size?: "sm" | "md";
  /** The place already says "API key" above the form. */
  keyLabelHidden?: boolean;
  /** Start in the field for the key. */
  takeFocus?: boolean;
  /** While the address is asked about the key. */
  onChecking?: (checking: boolean) => void;
  onSaved: (reply: SaveClaudeKeyReply) => void;
  onCancel?: () => void;
}

interface Problem {
  field: "key" | "url" | null;
  text: string;
}

/** Where a person types an API key and where it goes. The key stays in here
 *  until it is saved. */
export function ApiKeyForm({
  saved,
  turnOn,
  submitLabel,
  size = "md",
  keyLabelHidden = false,
  takeFocus = false,
  onChecking,
  onSaved,
  onCancel,
}: ApiKeyFormProps) {
  const { t } = useTranslation("settings");
  const id = useId();
  const keyRef = useRef<HTMLInputElement>(null);
  const urlRef = useRef<HTMLInputElement>(null);
  const submitRef = useRef<HTMLButtonElement>(null);
  const [key, setKey] = useState("");
  const [url, setUrl] = useState(saved?.base_url ?? "");
  const [problem, setProblem] = useState<Problem | null>(null);
  const [checking, setIsChecking] = useState(false);
  const setChecking = (now: boolean) => {
    setIsChecking(now);
    onChecking?.(now);
  };

  useEffect(() => {
    if (takeFocus) keyRef.current?.focus();
  }, [takeFocus]);
  useEffect(() => {
    if (problem?.field === "key") keyRef.current?.focus();
    if (problem?.field === "url") urlRef.current?.focus();
    // It could not take the focus while it was off.
    if (problem?.field === null) submitRef.current?.focus();
  }, [problem]);

  const problemOf = ({ outcome, host }: SaveClaudeKeyReply): Problem | null => {
    switch (outcome) {
      case "saved":
        return null;
      case "empty_key":
        return { field: "key", text: t("api_key_empty") };
      case "not_a_key":
        return { field: "key", text: t("api_key_not_a_key") };
      case "bad_url":
        return { field: "url", text: t(startsLikeWeb(url) ? "api_key_broken_url" : "api_key_bad_url") };
      case "url_login":
        return { field: "url", text: t("api_key_url_login") };
      case "refused": {
        const text = url.trim() ? t("api_key_refused", { host }) : t("api_key_refused_anthropic", { host });
        return { field: "key", text };
      }
    }
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (checking) return;
    setProblem(null);
    setChecking(true);
    try {
      const reply = await saveClaudeApiKey(key, url, turnOn);
      const wrong = problemOf(reply);
      setChecking(false);
      if (wrong) return setProblem(wrong);
      useAppStore.getState().setClaudeSignIn(reply.status, true);
      onSaved(reply);
    } catch (error) {
      setChecking(false);
      setProblem({ field: null, text: String(error) });
    }
  };
  const edit = (set: (text: string) => void) => (event: { target: { value: string } }) => {
    set(event.target.value);
    setProblem(null);
  };

  const wrongKey = problem?.field === "key";
  const wrongUrl = problem?.field === "url";
  const unencrypted = isUnencrypted(url);
  const moved = saved !== null && isOtherAddress(url, saved.base_url);
  const input = `${settings.input} ${styles.input}`;
  return (
    <form className={styles.form} onSubmit={(event) => void submit(event)}>
      <label className={styles.field}>
        <span className={keyLabelHidden ? styles.hiddenLabel : styles.label}>{t("api_key_label")}</span>
        <input
          ref={keyRef}
          className={input}
          type="password"
          autoComplete="off"
          spellCheck={false}
          placeholder="sk-ant-…"
          value={key}
          onChange={edit(setKey)}
          readOnly={checking}
          aria-invalid={wrongKey}
          aria-describedby={wrongKey ? `${id}-key` : undefined}
        />
      </label>
      {wrongKey && (
        <p id={`${id}-key`} className={styles.error} role="alert">
          {problem.text}
        </p>
      )}
      <label className={styles.field}>
        <span className={styles.label}>{t("api_key_base_url")}</span>
        <input
          ref={urlRef}
          className={input}
          type="text"
          inputMode="url"
          autoComplete="off"
          spellCheck={false}
          placeholder="https://api.anthropic.com"
          value={url}
          onChange={edit(setUrl)}
          readOnly={checking}
          aria-invalid={wrongUrl}
          aria-describedby={`${id}-url`}
        />
      </label>
      <div id={`${id}-url`}>
        {wrongUrl && (
          <p className={styles.error} role="alert">
            {problem.text}
          </p>
        )}
        {unencrypted && <p className={styles.warning}>{t("api_key_plain_http")}</p>}
        {moved && <p className={styles.warning}>{t("api_key_moved")}</p>}
        {!wrongUrl && !unencrypted && <p className={styles.hint}>{t("api_key_base_url_hint")}</p>}
      </div>
      {problem?.field === null && (
        <p className={styles.error} role="alert">
          {problem.text}
        </p>
      )}
      <div className={styles.actions}>
        <Button ref={submitRef} type="submit" variant="primary" size={size} disabled={checking}>
          {submitLabel}
        </Button>
        {checking ? (
          <LoadingLabel className={styles.hint} label={t("api_key_checking")} />
        ) : (
          onCancel && (
            <Button size={size} onClick={onCancel}>
              {t("auth_cancel")}
            </Button>
          )
        )}
      </div>
    </form>
  );
}
