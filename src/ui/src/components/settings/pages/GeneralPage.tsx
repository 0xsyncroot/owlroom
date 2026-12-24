import { PagePart } from "../SettingsHeading";
import { AppsSettings } from "../sections/AppsSettings";
import { CliSettings } from "../sections/CliSettings";
import { GeneralSettings } from "../sections/GeneralSettings";
import { HelpSettings } from "../sections/HelpSettings";

export function GeneralPage() {
  return (
    <>
      <GeneralSettings />
      <PagePart id="apps">
        <AppsSettings />
      </PagePart>
      <PagePart id="cli">
        <CliSettings />
      </PagePart>
      <PagePart id="help">
        <HelpSettings />
      </PagePart>
    </>
  );
}
