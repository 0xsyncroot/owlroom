import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../../stores/useAppStore";
import { setAppSetting } from "../../../services/tauri";
import { SettingRow, SettingToggle } from "../SettingRow";
import { defaultBool, isKeyModified } from "../registry";
import styles from "../Settings.module.css";

/** The Owlroom MCP row of the page for other agents. */
export function ExperimentalSettings() {
  const { t } = useTranslation("settings");
  const owlroomMcpEnabled = useAppStore((s) => s.owlroomMcpEnabled);
  const setOwlroomMcpEnabled = useAppStore((s) => s.setOwlroomMcpEnabled);
  const [error, setError] = useState<string | null>(null);
  const handleOwlroomMcpToggle = async () => {
    const next = !owlroomMcpEnabled;
    setOwlroomMcpEnabled(next);
    try {
      setError(null);
      await setAppSetting("owlroom_mcp_enabled", next ? "true" : "false");
    } catch (e) {
      setOwlroomMcpEnabled(!next); // revert optimistic update on failure
      setError(String(e));
    }
  };

  return (
    <>
      {error && (
        <div className={styles.error} role="alert">
          {error}
        </div>
      )}

      <SettingRow
        id="owlroom-mcp"
        anchorId="owlroom-mcp-setting"
        label={t("experimental_owlroom_mcp")}
        description={t("experimental_owlroom_mcp_desc")}
        modified={isKeyModified("owlroom_mcp_enabled", String(owlroomMcpEnabled))}
        onReset={() => {
          if (owlroomMcpEnabled !== defaultBool("owlroom_mcp_enabled")) {
            void handleOwlroomMcpToggle();
          }
        }}
      >
        <SettingToggle
          checked={owlroomMcpEnabled}
          label={t("experimental_owlroom_mcp_aria")}
          onChange={() => void handleOwlroomMcpToggle()}
        />
      </SettingRow>
    </>
  );
}
