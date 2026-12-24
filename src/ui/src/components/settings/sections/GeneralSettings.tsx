import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../../stores/useAppStore";
import { getAppSetting, setAppSetting } from "../../../services/tauri";
import i18n, { isSupportedLanguage } from "../../../i18n";
import { SectionTitle } from "../SettingsHeading";
import { SettingGroup, SettingRow, SettingToggle } from "../SettingRow";
import { defaultBool, defaultOf, isKeyModified } from "../registry";
import styles from "../Settings.module.css";
import { Icon } from "../../ui";

export function GeneralSettings() {
  const { t } = useTranslation("settings");
  const { t: tCommon } = useTranslation("common");
  const worktreeBaseDir = useAppStore((s) => s.worktreeBaseDir);
  const setWorktreeBaseDir = useAppStore((s) => s.setWorktreeBaseDir);
  const fileDialogAvailable = useAppStore((s) => s.fileDialogAvailable);
  const browseAvailable = fileDialogAvailable !== false;
  const [path, setPath] = useState(worktreeBaseDir);
  const [trayEnabled, setTrayEnabled] = useState(defaultBool("tray_enabled"));
  const [language, setLanguageState] = useState(defaultOf("language"));
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setPath(worktreeBaseDir);
  }, [worktreeBaseDir]);

  useEffect(() => {
    getAppSetting("tray_enabled")
      .then((val) => setTrayEnabled(val !== "false"))
      .catch(() => {});
    getAppSetting("language")
      .then((val) => { if (val && isSupportedLanguage(val)) setLanguageState(val); })
      .catch(() => {});
  }, []);

  const handlePathBlur = async () => {
    const trimmed = path.trim();
    if (trimmed && trimmed !== worktreeBaseDir) {
      try {
        setError(null);
        await setAppSetting("worktree_base_dir", trimmed);
        setWorktreeBaseDir(trimmed);
      } catch (e) {
        setError(String(e));
      }
    }
  };

  const handleTrayToggle = async () => {
    const next = !trayEnabled;
    setTrayEnabled(next);
    try {
      setError(null);
      await setAppSetting("tray_enabled", next ? "true" : "false");
    } catch (e) {
      setTrayEnabled(!next);
      setError(String(e));
    }
  };

  const handleLanguageChange = async (next: string) => {
    const prev = language;
    setLanguageState(next);
    try {
      setError(null);
      await setAppSetting("language", next);
      await i18n.changeLanguage(next);
    } catch (e) {
      setLanguageState(prev);
      setError(String(e));
    }
  };

  return (
    <div>
      <SectionTitle>{t("nav_general")}</SectionTitle>

      {error && <div className={styles.error}>{error}</div>}

      <SettingGroup>
        <SettingRow
          id="language"
          label={t("general_language")}
          description={t("general_language_desc")}
          modified={isKeyModified("language", language)}
          onReset={() => void handleLanguageChange(defaultOf("language"))}
        >
          <select
            className={styles.select}
            value={language}
            aria-label={t("general_language")}
            onChange={(e) => void handleLanguageChange(e.target.value)}
          >
            <option value="en">{t("general_language_en")}</option>
            <option value="es">{t("general_language_es")}</option>
            <option value="pt-BR">{t("general_language_pt_br")}</option>
            <option value="ja">{t("general_language_ja")}</option>
            <option value="zh-CN">{t("general_language_zh_cn")}</option>
            <option value="de">{t("general_language_de")}</option>
            <option value="fr">{t("general_language_fr")}</option>
          </select>
        </SettingRow>

        <SettingRow id="worktree-base-dir" label={t("general_worktree_dir")} description={t("general_worktree_desc")}>
          <div className={styles.inlineControl}>
            <input
              className={`${styles.input} ${styles.pathInput}`}
              value={path}
              title={path || undefined}
              onChange={(e) => setPath(e.target.value)}
              onBlur={handlePathBlur}
              placeholder={t("general_worktree_placeholder")}
            />
            {browseAvailable && (
              <button
                className={styles.iconBtn}
                onClick={async () => {
                  try {
                    const selected = await open({ directory: true, multiple: false });
                    if (selected) {
                      setPath(selected);
                      setError(null);
                      await setAppSetting("worktree_base_dir", selected);
                      setWorktreeBaseDir(selected);
                    }
                  } catch (e) {
                    setError(String(e));
                  }
                }}
                title={tCommon("browse")}
              >
                <Icon name="folder-open" size={14} />
              </button>
            )}
          </div>
          {!browseAvailable && (
            <div className={styles.fieldHint}>{tCommon("file_picker_unavailable")}</div>
          )}
        </SettingRow>

        <SettingRow
          id="system-tray"
          label={t("general_system_tray")}
          description={t("general_system_tray_desc")}
          modified={isKeyModified("tray_enabled", String(trayEnabled))}
          onReset={() => {
            if (trayEnabled !== defaultBool("tray_enabled")) void handleTrayToggle();
          }}
        >
          <SettingToggle
            checked={trayEnabled}
            label={t("general_system_tray")}
            onChange={() => void handleTrayToggle()}
          />
        </SettingRow>
      </SettingGroup>
    </div>
  );
}
