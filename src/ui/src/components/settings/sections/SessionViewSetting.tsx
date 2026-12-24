import { useState } from "react";
import { useTranslation } from "react-i18next";
import { setAppSetting } from "../../../services/tauri";
import { useAppStore } from "../../../stores/useAppStore";
import { DEFAULT_VIEW, type ClaudeView } from "../../claude-chat/sessionView";
import { SegmentedControl } from "../../ui";
import { SettingRow } from "../SettingRow";
import styles from "../Settings.module.css";

/** Whether Claude sessions open as a chat or as the terminal. */
export function SessionViewSetting() {
  const { t } = useTranslation("settings");
  const view = useAppStore((s) => s.claudeDefaultView);
  const setView = useAppStore((s) => s.setClaudeDefaultView);
  const [error, setError] = useState<string | null>(null);

  const choose = async (next: ClaudeView) => {
    setView(next);
    setError(null);
    try {
      await setAppSetting("claude_session_view", next);
    } catch (e) {
      setView(view);
      setError(String(e));
    }
  };

  return (
    <SettingRow
      id="claude-session-view"
      label={t("claude_session_view")}
      description={
        <>
          {t("claude_session_view_desc")}
          {error && (
            <div className={styles.error} role="alert">
              {error}
            </div>
          )}
        </>
      }
      modified={view !== DEFAULT_VIEW}
      onReset={() => void choose(DEFAULT_VIEW)}
    >
      <SegmentedControl
        aria-label={t("claude_session_view")}
        size="sm"
        value={view}
        onChange={(next) => void choose(next)}
        options={[
          { value: "chat", label: t("claude_session_view_chat") },
          { value: "terminal", label: t("claude_session_view_terminal") },
        ]}
      />
    </SettingRow>
  );
}
