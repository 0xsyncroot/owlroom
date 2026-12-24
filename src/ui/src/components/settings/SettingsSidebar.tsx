import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { RepoIcon } from "../shared/RepoIcon";
import { BoundedScrollPane } from "../shared/BoundedScrollPane";
import { asTranslate, SETTINGS_SECTIONS } from "./registry";
import styles from "./SettingsNav.module.css";
import { Icon } from "../ui";

export function SettingsSidebar({
  activeId,
  modifiedCounts = {},
}: {
  /** Page on screen: an id from the registry, or `repo:<id>`. */
  activeId: string;
  /** Modified setting count per page id; shown (mono, muted) when above 0. */
  modifiedCounts?: Record<string, number>;
}) {
  const { t } = useTranslation(["common", "settings"]);
  const tr = asTranslate(t);
  const setSettingsSection = useAppStore((s) => s.setSettingsSection);
  const closeSettings = useAppStore((s) => s.closeSettings);
  const repositories = useAppStore((s) => s.repositories);

  const item = (id: string, label: string) => {
    const active = activeId === id;
    const count = modifiedCounts[id] ?? 0;
    return (
      <button
        key={id}
        type="button"
        className={active ? styles.itemActive : styles.item}
        aria-current={active ? "page" : undefined}
        onClick={() => setSettingsSection(id)}
      >
        <span className={styles.itemName}>{label}</span>
        {count > 0 && (
          <span
            className={styles.count}
            aria-label={t("settings:nav_modified_count_aria", { count })}
          >
            {count}
          </span>
        )}
      </button>
    );
  };

  return (
    <nav className={styles.nav} aria-label={t("settings:settings_title")}>
      <div className={styles.header}>
        <button type="button" className={styles.backLink} onClick={closeSettings}>
          <Icon name="arrow-left" size={14} aria-hidden="true" />
          <span>{t("common:back_to_app")}</span>
        </button>
      </div>
      <BoundedScrollPane className={styles.scroll}>
        <div className={styles.group}>
          {SETTINGS_SECTIONS.map((s) => item(s.id, tr(`settings:${s.labelKey}`)))}
        </div>
        <RepositoryEntries
          repositories={repositories}
          activeId={activeId}
          onPick={setSettingsSection}
          label={t("settings:group_repositories")}
        />
      </BoundedScrollPane>
    </nav>
  );
}

function RepositoryEntries({
  repositories,
  activeId,
  onPick,
  label,
}: {
  repositories: { id: string; name: string; icon?: string | null }[];
  activeId: string;
  onPick: (id: string) => void;
  label: string;
}) {
  if (repositories.length === 0) return null;
  return (
    <div className={styles.group}>
      <span className={styles.groupLabel}>{label}</span>
      {repositories.map((repo) => {
        const sectionId = `repo:${repo.id}`;
        const active = activeId === sectionId;
        return (
          <button
            key={repo.id}
            type="button"
            className={active ? styles.repoItemActive : styles.repoItem}
            aria-current={active ? "page" : undefined}
            onClick={() => onPick(sectionId)}
          >
            {repo.icon && <RepoIcon icon={repo.icon} size={14} className={styles.repoIcon} />}
            <span className={styles.itemName}>{repo.name}</span>
          </button>
        );
      })}
    </div>
  );
}
