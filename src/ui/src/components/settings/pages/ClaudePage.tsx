import { useTranslation } from "react-i18next";
import { ClaudeAccountsSetting } from "../../auth/ClaudeAccountsSetting";
import { ClaudeCodeAuthSetting } from "../../auth/ClaudeCodeAuthSetting";
import { PagePart, PageTitle } from "../SettingsHeading";
import { SettingGroup } from "../SettingRow";
import { ClaudeFlagsSettings } from "../sections/ClaudeFlagsSettings";
import { ClaudeOpenModeSetting } from "../sections/ClaudeOpenModeSetting";
import { ClaudeRestSetting } from "../sections/ClaudeRestSetting";
import { SessionViewSetting } from "../sections/SessionViewSetting";

export function ClaudePage() {
  const { t } = useTranslation("settings");
  return (
    <>
      <PageTitle>{t("nav_claude")}</PageTitle>
      <SettingGroup>
        <ClaudeCodeAuthSetting />
        <ClaudeAccountsSetting />
      </SettingGroup>
      <PagePart id="claude-sessions">
        <SettingGroup title={t("claude_sessions_title")}>
          <SessionViewSetting />
          <ClaudeOpenModeSetting />
          <ClaudeRestSetting />
        </SettingGroup>
      </PagePart>
      <PagePart id="claude-flags">
        <ClaudeFlagsSettings scope={{ kind: "global" }} />
      </PagePart>
    </>
  );
}
