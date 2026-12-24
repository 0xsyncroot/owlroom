import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getAppSetting, setAppSetting } from "../../../services/tauri";
import { SettingRow, SettingToggle } from "../SettingRow";
import { defaultBool, isKeyModified } from "../registry";
import styles from "../Settings.module.css";

const KEY = "archive_on_merge";

export function ArchiveOnMergeSetting() {
  const { t } = useTranslation("settings");
  const [enabled, setEnabled] = useState(defaultBool(KEY));
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    getAppSetting(KEY)
      .then((val) => setEnabled(val === "true"))
      .catch(() => {});
  }, []);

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
    <SettingRow
      id="archive-on-merge"
      label={t("general_archive_on_merge")}
      description={
        <>
          {t("general_archive_on_merge_desc")}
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
      <SettingToggle checked={enabled} label={t("general_archive_on_merge")} onChange={() => void toggle()} />
    </SettingRow>
  );
}
