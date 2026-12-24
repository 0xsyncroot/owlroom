import { useTranslation } from "react-i18next";
import { PagePart, PageTitle } from "../SettingsHeading";
import { KeyboardSettings } from "../sections/KeyboardSettings";
import { NotificationsSettings } from "../sections/NotificationsSettings";

/** Notifications come first: below the long shortcut list nobody finds them. */
export function KeyboardNotificationsPage() {
  const { t } = useTranslation("settings");
  return (
    <>
      <PageTitle>{t("nav_keyboard_notifications")}</PageTitle>
      <PagePart id="notifications">
        <NotificationsSettings />
      </PagePart>
      <PagePart id="keyboard">
        <KeyboardSettings />
      </PagePart>
    </>
  );
}
