import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  listBuiltinClaudettePlugins,
  setBuiltinClaudettePluginEnabled,
} from "../../../services/claudettePlugins";
import { SettingRow, SettingToggle } from "../SettingRow";
import styles from "../Settings.module.css";

/** Built-in tool that puts files into the chat. */
const PLUGIN = "send_to_user";

export function AgentAttachmentsSetting() {
  const { t } = useTranslation("settings");
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    const plugins = await listBuiltinClaudettePlugins();
    setEnabled(plugins.find((p) => p.name === PLUGIN)?.enabled ?? null);
  }, []);

  useEffect(() => {
    load().catch((e: unknown) => setError(String(e)));
  }, [load]);

  const toggle = async (next: boolean) => {
    try {
      setError(null);
      await setBuiltinClaudettePluginEnabled(PLUGIN, next);
      await load();
    } catch (e) {
      setError(String(e));
    }
  };

  // The build doesn't ship the tool: nothing to switch.
  if (enabled === null && error === null) return null;

  return (
    <SettingRow
      id="agent-attachments"
      label={t("agent_attachments")}
      description={
        <>
          {t("agent_attachments_desc")}
          {error && (
            <div className={styles.error} role="alert">
              {error}
            </div>
          )}
        </>
      }
    >
      <SettingToggle
        checked={enabled === true}
        disabled={enabled === null}
        label={t("agent_attachments")}
        onChange={(next) => void toggle(next)}
      />
    </SettingRow>
  );
}
