import { useState } from "react";
import { useTranslation } from "react-i18next";
import { tooltipAttributes } from "../../hotkeys/display";
import { isMacHotkeyPlatform } from "../../hotkeys/platform";
import { useAppStore } from "../../stores/useAppStore";
import { Icon } from "../ui";
import { HelpMenu } from "./HelpMenu";
import styles from "./SidebarFooter.module.css";
import { UsageFooterButton } from "./UsageFooterButton";
import { shareThisMachine } from "./workspaceActions";

/** What stands under the list: the two that people look for by name, then the
 *  rest, each with a word under its icon. */
export function SidebarFooter() {
  const { t } = useTranslation("sidebar");
  const openModal = useAppStore((s) => s.openModal);
  const openSettings = useAppStore((s) => s.openSettings);
  const keybindings = useAppStore((s) => s.keybindings);
  return (
    <div className={styles.footer}>
      <div className={styles.named}>
        <button className={styles.wide} onClick={() => openModal("addRepo")} title={t("add_repository")}>
          <Icon name="add" size={16} />
          <span className={styles.label}>{t("add_repository")}</span>
        </button>
        <button
          className={styles.wide}
          onClick={() => openSettings()}
          {...tooltipAttributes(t("settings"), "global.open-settings", keybindings, isMacHotkeyPlatform())}
          aria-label={t("settings")}
        >
          <Icon name="settings" size={16} />
          <span className={styles.label}>{t("settings")}</span>
        </button>
      </div>
      <div className={styles.rest}>
        <button className={styles.item} onClick={() => openModal("addRemote")} title={t("add_remote")}>
          <Icon name="connect" size={16} />
          <span className={styles.label}>{t("footer_connect")}</span>
        </button>
        <ShareButton />
        <UsageFooterButton className={styles.item} labelClassName={styles.label} />
        <HelpMenu
          buttonClassName={styles.item}
          labelClassName={styles.label}
          label={t("footer_help")}
          triggerLabel={t("help_menu_trigger")}
        />
      </div>
    </div>
  );
}

function ShareButton() {
  const { t } = useTranslation("sidebar");
  const openModal = useAppStore((s) => s.openModal);
  const running = useAppStore((s) => s.localServerRunning);
  const [loading, setLoading] = useState(false);

  const handleClick = async () => {
    setLoading(true);
    if (await shareThisMachine()) openModal("share");
    setLoading(false);
  };

  return (
    <button
      className={`${styles.item}${running ? ` ${styles.on}` : ""}`}
      onClick={handleClick}
      title={running ? t("share_active_title") : t("share_inactive_title")}
      disabled={loading}
    >
      <Icon name="remote" size={16} />
      <span className={styles.label}>{running ? t("footer_sharing") : t("footer_share")}</span>
    </button>
  );
}
