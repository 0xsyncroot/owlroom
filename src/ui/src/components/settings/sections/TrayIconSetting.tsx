import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getAppSetting, setAppSetting } from "../../../services/tauri";
import { SettingGroup, SettingRow } from "../SettingRow";
import { defaultBool, defaultOf, isKeyModified } from "../registry";
import styles from "../Settings.module.css";

const TRAY_ICON_STYLES = ["auto", "light", "dark", "color"] as const;
type TrayIconStyle = (typeof TRAY_ICON_STYLES)[number];

const DEFAULT_STYLE = defaultOf("tray_icon_style") as TrayIconStyle;

function isTrayIconStyle(value: string | null): value is TrayIconStyle {
  return TRAY_ICON_STYLES.some((s) => s === value);
}

/** Tray icon colour; off while the tray itself (General) is off. */
export function TrayIconSetting() {
  const { t } = useTranslation("settings");
  const [trayEnabled, setTrayEnabled] = useState(defaultBool("tray_enabled"));
  const [style, setStyle] = useState<TrayIconStyle>(DEFAULT_STYLE);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    getAppSetting("tray_enabled")
      .then((val) => setTrayEnabled(val !== "false"))
      .catch(() => {});
    getAppSetting("tray_icon_style")
      .then((val) => setStyle(isTrayIconStyle(val) ? val : DEFAULT_STYLE))
      .catch(() => {});
  }, []);

  const change = async (next: TrayIconStyle) => {
    const previous = style;
    setStyle(next);
    try {
      setError(null);
      await setAppSetting("tray_icon_style", next);
    } catch (e) {
      setStyle(previous);
      setError(String(e));
    }
  };

  return (
    <SettingGroup>
      <SettingRow
        id="tray-icon-style"
        label={t("general_tray_icon_style")}
        description={
          <>
            {trayEnabled ? t("general_tray_icon_style_desc") : t("general_tray_icon_style_off")}
            {error && (
              <div className={styles.error} role="alert">
                {error}
              </div>
            )}
          </>
        }
        modified={isKeyModified("tray_icon_style", style)}
        onReset={() => void change(DEFAULT_STYLE)}
      >
        <select
          className={styles.select}
          value={style}
          aria-label={t("general_tray_icon_style")}
          disabled={!trayEnabled}
          onChange={(e) => {
            if (isTrayIconStyle(e.target.value)) void change(e.target.value);
          }}
        >
          <option value="auto">{t("general_tray_auto")}</option>
          <option value="light">{t("general_tray_light")}</option>
          <option value="dark">{t("general_tray_dark")}</option>
          <option value="color">{t("general_tray_color")}</option>
        </select>
      </SettingRow>
    </SettingGroup>
  );
}
