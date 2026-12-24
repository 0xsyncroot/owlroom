import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getVersion } from "@tauri-apps/api/app";
import { useAppStore } from "../../../stores/useAppStore";
import { openUrl } from "../../../services/tauri";
import {
  HELP_DOCS_URL,
  HELP_ISSUES_URL,
  HELP_CHANGELOG_URL,
} from "../../../helpUrls";
import { SettingGroup } from "../SettingRow";
import { SectionTitle } from "../SettingsHeading";
import styles from "../Settings.module.css";
import { Icon } from "../../ui";

export function HelpSettings() {
  const { t } = useTranslation(["settings", "chat"]);
  const openModal = useAppStore((s) => s.openModal);
  const [appVersion, setAppVersion] = useState("");

  useEffect(() => {
    getVersion().then(setAppVersion).catch(() => {});
  }, []);

  const openChangelog = () => {
    void openUrl(HELP_CHANGELOG_URL).catch(() => {});
  };

  return (
    <div>
      <SectionTitle>{t("help_title")}</SectionTitle>

      <SettingGroup>
        <div className={styles.settingRow}>
          <div className={styles.settingInfo}>
            <div className={styles.settingLabel}>{t("help_version_label")}</div>
            <div className={styles.settingDescription}>
              {appVersion ? t("chat:slash_version", { version: appVersion }) : "—"}
            </div>
          </div>
          <div className={styles.settingControl}>
            <button
              className={styles.iconBtn}
              onClick={openChangelog}
            >
              <Icon name="open-external" size={14} />
              {t("help_view_changelog")}
            </button>
          </div>
        </div>

        <div className={styles.settingRow}>
          <div className={styles.settingInfo}>
            <div className={styles.settingLabel}>{t("help_shortcuts_label")}</div>
            <div className={styles.settingDescription}>
              {t("help_shortcuts_description")}
            </div>
          </div>
          <div className={styles.settingControl}>
            <button
              className={styles.iconBtn}
              onClick={() => openModal("keyboard-shortcuts")}
            >
              <Icon name="keyboard" size={14} />
              {t("help_shortcuts_button")}
            </button>
          </div>
        </div>

        <div className={styles.settingRow}>
          <div className={styles.settingInfo}>
            <div className={styles.settingLabel}>{t("help_docs_label")}</div>
            <div className={styles.settingDescription}>
              {t("help_docs_description")}
            </div>
          </div>
          <div className={styles.settingControl}>
            <button
              className={styles.iconBtn}
              onClick={() => void openUrl(HELP_DOCS_URL).catch(() => {})}
            >
              <Icon name="file-text" size={14} />
              {t("help_docs_button")}
            </button>
          </div>
        </div>

        <div className={styles.settingRow}>
          <div className={styles.settingInfo}>
            <div className={styles.settingLabel}>{t("help_issues_label")}</div>
            <div className={styles.settingDescription}>
              {t("help_issues_description")}
            </div>
          </div>
          <div className={styles.settingControl}>
            <button
              className={styles.iconBtn}
              onClick={() => void openUrl(HELP_ISSUES_URL).catch(() => {})}
            >
              <Icon name="report-bug" size={14} />
              {t("help_issues_button")}
            </button>
          </div>
        </div>
      </SettingGroup>
    </div>
  );
}
