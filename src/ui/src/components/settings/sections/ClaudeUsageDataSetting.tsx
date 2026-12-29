import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { HELP_PRIVACY_URL } from "../../../helpUrls";
import { getAppSetting, openUrl, setAppSetting } from "../../../services/tauri";
import { Button } from "../../ui";
import { SettingRow, SettingToggle } from "../SettingRow";
import { defaultBool, isKeyModified } from "../registry";
import styles from "../Settings.module.css";
import own from "./ClaudeUsageDataSetting.module.css";

const KEY = "claude_usage_data_enabled";

/** Whether Claude Code tells Anthropic how it is used and what failed in it. */
export function ClaudeUsageDataSetting() {
  const { t } = useTranslation("settings");
  const [sent, setSent] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    getAppSetting(KEY)
      .then((stored) => current && setSent(stored !== "false"))
      .catch((e: unknown) => current && setError(String(e)));
    return () => {
      current = false;
    };
  }, []);

  const choose = async (next: boolean) => {
    const before = sent;
    setSent(next);
    setError(null);
    try {
      await setAppSetting(KEY, String(next));
    } catch (e) {
      // Never show it off while it is still sent.
      setSent(before);
      setError(String(e));
    }
  };

  return (
    <SettingRow
      id="claude-usage-data"
      label={t("claude_usage_data")}
      description={
        <>
          {t("claude_usage_data_desc")}
          <div className={own.where}>
            <Button variant="secondary" size="sm" onClick={() => void openUrl(HELP_PRIVACY_URL).catch(() => {})}>
              {t("claude_usage_data_where")}
            </Button>
          </div>
          {error && (
            <div className={styles.error} role="alert">
              {error}
            </div>
          )}
        </>
      }
      modified={sent !== null && isKeyModified(KEY, String(sent))}
      onReset={() => void choose(defaultBool(KEY))}
    >
      {sent !== null && (
        <SettingToggle checked={sent} label={t("claude_usage_data")} onChange={(next) => void choose(next)} />
      )}
    </SettingRow>
  );
}
