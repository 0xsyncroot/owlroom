import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getAppSetting, setAppSetting } from "../../../services/tauri";
import { useAppStore } from "../../../stores/useAppStore";
import { SettingRow, SettingToggle } from "../SettingRow";
import { defaultBool, isKeyModified } from "../registry";
import styles from "../Settings.module.css";

const KEY = "factory_subagent_notifications";

export function FactorySubagentNotificationsSetting() {
  const { t } = useTranslation("settings");
  const [enabled, setEnabledLocal] = useState(defaultBool(KEY));
  const setEnabledInStore = useAppStore((s) => s.setFactorySubagentNotifications);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    getAppSetting(KEY)
      .then((val) => {
        setEnabledLocal(val === "true");
        setEnabledInStore(val === "true");
      })
      .catch(() => {});
  }, [setEnabledInStore]);

  const toggle = async () => {
    const next = !enabled;
    setEnabledLocal(next);
    setEnabledInStore(next);
    try {
      setError(null);
      await setAppSetting(KEY, next ? "true" : "false");
    } catch (e) {
      setEnabledLocal(!next);
      setEnabledInStore(!next);
      setError(String(e));
    }
  };

  return (
    <SettingRow
      id="factory-subagent-notifications"
      label={t("notifications_factory_subagent")}
      description={
        <>
          {t("notifications_factory_subagent_desc")}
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
      <SettingToggle
        checked={enabled}
        label={t("notifications_factory_subagent")}
        onChange={() => void toggle()}
      />
    </SettingRow>
  );
}
