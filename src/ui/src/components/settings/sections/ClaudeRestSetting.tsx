import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getAppSetting, setAppSetting } from "../../../services/tauri";
import { SegmentedControl } from "../../ui";
import { SettingRow } from "../SettingRow";
import styles from "../Settings.module.css";

const KEY = "claude_rest_after_minutes";
const NEVER = "0";
const DEFAULT = "15";
const CHOICES = [NEVER, "15", "30", "60"] as const;
type Choice = (typeof CHOICES)[number];

const isChoice = (stored: string | null): stored is Choice =>
  (CHOICES as readonly (string | null)[]).includes(stored);

/** After how long a session that nobody uses gives its processes back. */
export function ClaudeRestSetting() {
  const { t } = useTranslation("settings");
  const [after, setAfter] = useState<Choice | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    getAppSetting(KEY)
      .then((stored) => current && setAfter(isChoice(stored) ? stored : DEFAULT))
      .catch((e: unknown) => current && setError(String(e)));
    return () => {
      current = false;
    };
  }, []);

  const choose = async (next: Choice) => {
    const before = after;
    setAfter(next);
    setError(null);
    try {
      await setAppSetting(KEY, next);
    } catch (e) {
      setAfter(before);
      setError(String(e));
    }
  };

  return (
    <SettingRow
      id="claude-rest"
      label={t("claude_rest")}
      description={
        <>
          {t("claude_rest_desc")}
          {error && (
            <div className={styles.error} role="alert">
              {error}
            </div>
          )}
        </>
      }
      modified={after !== null && after !== DEFAULT}
      onReset={() => void choose(DEFAULT)}
    >
      {after !== null && (
        <SegmentedControl
          aria-label={t("claude_rest")}
          size="sm"
          value={after}
          onChange={(next) => void choose(next)}
          options={CHOICES.map((value) => ({
            value,
            label: value === NEVER ? t("claude_rest_never") : t("claude_rest_minutes", { minutes: value }),
          }))}
        />
      )}
    </SettingRow>
  );
}
