import { PagePart } from "../SettingsHeading";
import { AppearanceSettings } from "../sections/AppearanceSettings";
import { EditorSettings } from "../sections/EditorSettings";

export function AppearancePage() {
  return (
    <>
      <AppearanceSettings />
      <PagePart id="editor">
        <EditorSettings />
      </PagePart>
    </>
  );
}
