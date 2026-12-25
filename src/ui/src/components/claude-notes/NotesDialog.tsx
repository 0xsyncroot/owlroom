import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Modal } from "../modals/Modal";
import { Icon } from "../ui";
import styles from "./ClaudeNotes.module.css";

/** A wide dialog with a cross, and its buttons at the bottom. */
export function NotesDialog({
  title,
  onClose,
  wide,
  actions,
  children,
}: {
  title: string;
  onClose: () => void;
  wide?: boolean;
  actions: ReactNode;
  children: ReactNode;
}) {
  const { t } = useTranslation("common");
  return (
    <Modal title={title} onClose={onClose} cardClassName={wide ? styles.wideCard : styles.card}>
      <button type="button" className={styles.close} aria-label={t("close")} onClick={onClose}>
        <Icon name="close" size={16} />
      </button>
      {children}
      <div className={styles.actions}>{actions}</div>
    </Modal>
  );
}
