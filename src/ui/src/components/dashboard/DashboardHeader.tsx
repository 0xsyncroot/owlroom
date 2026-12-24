import { useTranslation } from "react-i18next";
import { Button, Icon, Mascot } from "../ui";
import type { MascotPose } from "../ui";
import styles from "./DashboardView.module.css";

interface DashboardHeaderProps {
  runningCount: number;
  needYouCount: number;
  /** Omit to hide the button (the welcome card already holds the primary). */
  onNewWorkspace?: () => void;
  newWorkspaceDisabled?: boolean;
  /** Header mascot: working, done or idle (see dashboardMascotPose). */
  mascot?: MascotPose;
}

/**
 * Title and the view's single primary action. The counts below show how
 * many sessions run and wait; here the same is said to screen readers when
 * it changes ("3 agents running, 1 needs you.").
 */
export function DashboardHeader({
  runningCount,
  needYouCount,
  onNewWorkspace,
  newWorkspaceDisabled,
  mascot = "idle",
}: DashboardHeaderProps) {
  const { t } = useTranslation("dashboard");
  const { t: tc } = useTranslation();

  const running =
    runningCount > 0
      ? t("live_running", { count: runningCount })
      : t("live_none_running");
  const live =
    needYouCount > 0
      ? t("live_line", { running, needYou: t("live_need_you", { count: needYouCount }) })
      : t("live_line_running_only", { running });

  return (
    <header className={styles.header}>
      <div className={styles.headerLead}>
        <Mascot pose={mascot} size={32} />
        <h1 className={styles.title}>{tc("dashboard_title")}</h1>
        <p className={styles.visuallyHidden} aria-live="polite">
          {live}
        </p>
      </div>
      {onNewWorkspace && (
        <Button
          variant="primary"
          icon={<Icon name="add" size={14} />}
          onClick={onNewWorkspace}
          disabled={newWorkspaceDisabled}
        >
          {t("new_workspace")}
        </Button>
      )}
    </header>
  );
}
