import { useTranslation } from "react-i18next";
import { usePacedStore } from "../../hooks/usePacedStore";
import { Icon } from "../ui";
import styles from "./ProjectMarks.module.css";

/** On a project's row: its sessions are all open to others. */
export function ProjectMarks({ repoId }: { repoId: string }) {
  const { t } = useTranslation("panel");
  const shared = usePacedStore(
    (s) => s.localServerRunning && !!s.remoteScopes?.projects.includes(repoId),
  );
  if (!shared) return null;
  const label = t("project_remote_on");
  return (
    <span className={styles.scope} title={label}>
      <Icon name="remote" size={14} label={label} />
    </span>
  );
}
