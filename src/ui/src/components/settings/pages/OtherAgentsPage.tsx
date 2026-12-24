import { useTranslation } from "react-i18next";
import { PageTitle } from "../SettingsHeading";
import { SettingGroup } from "../SettingRow";
import { AgentAttachmentsSetting } from "../sections/AgentAttachmentsSetting";
import { CheckpointRetentionSetting } from "../sections/CheckpointRetentionSetting";
import { DocumentsEnabledSetting } from "../sections/DocumentsSettings";
import { ExperimentalSettings } from "../sections/ExperimentalSettings";
import { OtherAgentDefaults } from "../sections/OtherAgentDefaults";
import { ToolDisplaySettings } from "../sections/ToolDisplaySettings";

/** Everything that Claude sessions never read, in one place. */
export function OtherAgentsPage() {
  const { t } = useTranslation("settings");
  return (
    <>
      <PageTitle description={t("other_agents_desc")}>{t("nav_other_agents")}</PageTitle>
      <SettingGroup title={t("other_agents_new_chats")}>
        <OtherAgentDefaults />
      </SettingGroup>
      <SettingGroup title={t("other_agents_chat")}>
        <ToolDisplaySettings />
      </SettingGroup>
      <SettingGroup title={t("other_agents_tools")}>
        <ExperimentalSettings />
        <AgentAttachmentsSetting />
        <DocumentsEnabledSetting />
      </SettingGroup>
      <SettingGroup title={t("other_agents_files")}>
        <CheckpointRetentionSetting />
      </SettingGroup>
    </>
  );
}
