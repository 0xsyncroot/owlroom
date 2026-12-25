import { useState } from "react";
import { useTranslation } from "react-i18next";
import { setAppSetting } from "../../../services/tauri";
import { useAppStore } from "../../../stores/useAppStore";
import { SettingGroup, SettingRow, SettingToggle } from "../SettingRow";
import { defaultBool, isKeyModified } from "../registry";
import styles from "../Settings.module.css";

const KEY = "owlroom_terminal_enabled";

export function OwlroomTerminalSetting() {
  const { t } = useTranslation("settings");
  const enabled = useAppStore((s) => s.owlroomTerminalEnabled);
  const setEnabled = useAppStore((s) => s.setOwlroomTerminalEnabled);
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
        id="owlroom-terminal"
        label={t("general_owlroom_terminal")}
        description={
          <>
            {t("general_owlroom_terminal_desc")}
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
        <SettingToggle checked={enabled} label={t("general_owlroom_terminal")} onChange={() => void toggle()} />
      </SettingRow>
    </SettingGroup>
  );
}
