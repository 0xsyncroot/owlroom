import { useTranslation } from "react-i18next";
import { ClaudeAccountsSetting } from "../../auth/ClaudeAccountsSetting";
import { ClaudeSignInSetting } from "../../auth/ClaudeSignInSetting";
import { PagePart, PageTitle } from "../SettingsHeading";
import { SettingGroup } from "../SettingRow";
import { ClaudeFlagsSettings } from "../sections/ClaudeFlagsSettings";
import { ClaudeOpenModeSetting } from "../sections/ClaudeOpenModeSetting";
import { ClaudeRestSetting } from "../sections/ClaudeRestSetting";
import { ClaudeUsageDataSetting } from "../sections/ClaudeUsageDataSetting";
import { SessionViewSetting } from "../sections/SessionViewSetting";

export function ClaudePage() {
  const { t } = useTranslation("settings");
  return (
    <>
      <PageTitle>{t("nav_claude")}</PageTitle>
      <SettingGroup>
        <ClaudeSignInSetting />
        <ClaudeAccountsSetting />
      </SettingGroup>
      <PagePart id="claude-sessions">
        <SettingGroup title={t("claude_sessions_title")}>
          <SessionViewSetting />
          <ClaudeOpenModeSetting />
          <ClaudeRestSetting />
          <ClaudeUsageDataSetting />
        </SettingGroup>
      </PagePart>
      <PagePart id="claude-flags">
        <ClaudeFlagsSettings scope={{ kind: "global" }} />
      </PagePart>
    </>
  );
}
