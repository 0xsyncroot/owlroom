import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { Icon } from "../ui";
import { TASK_TEMPLATES, templateTime } from "./templates";
import styles from "./TaskTemplates.module.css";

/** Tasks to start from, while there are none. */
export function TaskTemplates() {
  const { t, i18n } = useTranslation("scheduler");
  const openModal = useAppStore((s) => s.openModal);
  return (
    <section className={styles.templates}>
      <h2 className={styles.heading}>{t("templates_label")}</h2>
      <div className={styles.grid}>
        {TASK_TEMPLATES.map((template) => (
          <button
            key={template.id}
            type="button"
            className={styles.template}
            onClick={() => openModal("createScheduledTask", { template: template.id })}
          >
            <span className={styles.sign}>
              <Icon name={template.icon} />
            </span>
            <span className={styles.text}>
              <span className={styles.title}>{t(`template_${template.id}_title`)}</span>
              <span>{t(`template_${template.id}_body`)}</span>
              <span className={styles.time}>{templateTime(template, t, i18n.language)}</span>
            </span>
          </button>
        ))}
      </div>
    </section>
  );
}
