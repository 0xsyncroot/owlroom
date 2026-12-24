import { useState } from "react";
import { useTranslation } from "react-i18next";
import { setAppSetting } from "../../../services/tauri";
import { useAppStore } from "../../../stores/useAppStore";
import { SettingGroup, SettingRow, SettingToggle } from "../SettingRow";
import { defaultBool, isKeyModified } from "../registry";
import styles from "../Settings.module.css";

const KEY = "claudette_terminal_enabled";

export function CoclaudeTerminalSetting() {
  const { t } = useTranslation("settings");
  const enabled = useAppStore((s) => s.claudetteTerminalEnabled);
  const setEnabled = useAppStore((s) => s.setClaudetteTerminalEnabled);
  const [error, setError] = useState<string | null>(null);

  const toggle = async () => {
    const next = !enabled;
    setEnabled(next);
    try {
      setError(null);
      await setAppSetting(KEY, next ? "true" : "false");
    } catch (e) {
      setEnabled(!next);
      setError(String(e));
    }
  };

  return (
    <SettingGroup>
      <SettingRow
        id="claudette-terminal"
        label={t("general_claudette_terminal")}
        description={
          <>
            {t("general_claudette_terminal_desc")}
            {error && (
              <div className={styles.error} role="alert">
                {error}
              </div>
            )}
          </>
        }
        modified={isKeyModified(KEY, String(enabled))}
        onReset={() => {
          if (enabled !== defaultBool(KEY)) void toggle();
        }}
      >
        <SettingToggle checked={enabled} label={t("general_claudette_terminal")} onChange={() => void toggle()} />
      </SettingRow>
    </SettingGroup>
  );
}
