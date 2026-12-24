import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getAppSetting, setAppSetting } from "../../../services/tauri";
import { SegmentedControl } from "../../ui";
import { SettingRow } from "../SettingRow";
import styles from "../Settings.module.css";

const KEY = "claude_open_mode";

/** `bypass`: Claude opens without permission prompts. `cli`: the person's
 *  own Claude settings decide. */
export type ClaudeOpenMode = "bypass" | "cli";

const DEFAULT_MODE: ClaudeOpenMode = "bypass";

/** Anything but "cli" is the default, as on the machine that opens Claude. */
export function claudeOpenMode(stored: string | null): ClaudeOpenMode {
  return stored === "cli" ? "cli" : DEFAULT_MODE;
}

export function ClaudeOpenModeSetting() {
  const { t } = useTranslation("settings");
  const [mode, setMode] = useState<ClaudeOpenMode | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    getAppSetting(KEY)
      .then((stored) => current && setMode(claudeOpenMode(stored)))
      .catch((e: unknown) => current && setError(String(e)));
    return () => {
      current = false;
    };
  }, []);

  const choose = async (next: ClaudeOpenMode) => {
    const before = mode;
    setMode(next);
    setError(null);
    try {
      await setAppSetting(KEY, next);
    } catch (e) {
      // Never show a permission choice that wasn't saved.
      setMode(before);
      setError(String(e));
    }
  };

  return (
    <SettingRow
      id="claude-open-mode"
      label={t("claude_open_mode")}
      description={
        <>
          {t("claude_open_mode_desc")}
          {error && (
            <div className={styles.error} role="alert">
              {error}
            </div>
          )}
        </>
      }
      modified={mode !== null && mode !== DEFAULT_MODE}
      onReset={() => void choose(DEFAULT_MODE)}
    >
      {mode !== null && (
        <SegmentedControl
          aria-label={t("claude_open_mode")}
          size="sm"
          value={mode}
          onChange={(next) => void choose(next)}
          options={[
            { value: "bypass", label: t("claude_open_mode_bypass") },
            { value: "cli", label: t("claude_open_mode_cli") },
          ]}
        />
      )}
    </SettingRow>
  );
}
