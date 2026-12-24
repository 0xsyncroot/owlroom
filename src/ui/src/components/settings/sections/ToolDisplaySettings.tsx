import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../../stores/useAppStore";
import { setAppSetting } from "../../../services/tauri";
import { SettingRow, SettingToggle } from "../SettingRow";
import { defaultBool, isKeyModified } from "../registry";
import styles from "../Settings.module.css";

/** How the chat of other agents draws tool calls and data; a Claude session
 *  draws its own. */
export function ToolDisplaySettings() {
  const { t } = useTranslation("settings");
  const toolDisplayMode = useAppStore((s) => s.toolDisplayMode);
  const setToolDisplayMode = useAppStore((s) => s.setToolDisplayMode);
  const extendedToolCallOutput = useAppStore((s) => s.extendedToolCallOutput);
  const setExtendedToolCallOutput = useAppStore((s) => s.setExtendedToolCallOutput);
  const richBlocksEnabled = useAppStore((s) => s.richBlocksEnabled);
  const setRichBlocksEnabled = useAppStore((s) => s.setRichBlocksEnabled);
  const [error, setError] = useState<string | null>(null);

  const handleToolDisplayToggle = async () => {
    const previous = toolDisplayMode;
    const next = previous === "grouped" ? "inline" : "grouped";
    setToolDisplayMode(next);
    try {
      setError(null);
      await setAppSetting("tool_display_mode", next);
    } catch (e) {
      setToolDisplayMode(previous);
      setError(String(e));
    }
  };

  const handleExtendedOutputToggle = async () => {
    const next = !extendedToolCallOutput;
    setExtendedToolCallOutput(next);
    try {
      setError(null);
      await setAppSetting("extended_tool_call_output", next ? "true" : "false");
    } catch (e) {
      setExtendedToolCallOutput(!next);
      setError(String(e));
    }
  };

  const handleRichBlocksToggle = async () => {
    const next = !richBlocksEnabled;
    setRichBlocksEnabled(next);
    try {
      setError(null);
      await setAppSetting("rich_blocks_enabled", next ? "true" : "false");
    } catch (e) {
      setRichBlocksEnabled(!next);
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
        id="group-tool-calls"
        label={t("appearance_group_tool_calls")}
        description={t("appearance_group_tool_calls_desc")}
        modified={isKeyModified("tool_display_mode", toolDisplayMode)}
        onReset={() => {
          if (toolDisplayMode !== "grouped") void handleToolDisplayToggle();
        }}
      >
        <SettingToggle
          checked={toolDisplayMode === "grouped"}
          label={t("appearance_group_tool_calls")}
          onChange={() => void handleToolDisplayToggle()}
        />
      </SettingRow>

      <SettingRow
        id="extended-tool-output"
        label={t("appearance_extended_tool_call_output")}
        description={t("appearance_extended_tool_call_output_desc")}
        modified={isKeyModified("extended_tool_call_output", String(extendedToolCallOutput))}
        onReset={() => {
          if (extendedToolCallOutput !== defaultBool("extended_tool_call_output")) {
            void handleExtendedOutputToggle();
          }
        }}
      >
        <SettingToggle
          checked={extendedToolCallOutput}
          label={t("appearance_extended_tool_call_output")}
          onChange={() => void handleExtendedOutputToggle()}
        />
      </SettingRow>

      <SettingRow
        id="rich-blocks"
        label={t("appearance_rich_blocks")}
        description={t("appearance_rich_blocks_desc")}
        modified={isKeyModified("rich_blocks_enabled", String(richBlocksEnabled))}
        onReset={() => {
          if (richBlocksEnabled !== defaultBool("rich_blocks_enabled")) {
            void handleRichBlocksToggle();
          }
        }}
      >
        <SettingToggle
          checked={richBlocksEnabled}
          label={t("appearance_rich_blocks")}
          onChange={() => void handleRichBlocksToggle()}
        />
      </SettingRow>
    </>
  );
}
