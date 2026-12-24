import { PagePart } from "../SettingsHeading";
import { GitSettings } from "../sections/GitSettings";
import { StorageSettings } from "../sections/StorageSettings";

export function GitPage() {
  return (
    <>
      <GitSettings />
      <PagePart id="storage">
        <StorageSettings />
      </PagePart>
    </>
  );
}
