import type { RefObject } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../../ui";
import styles from "./Files.module.css";
import { useFileDrop } from "./useFileDrop";

/** Takes files dropped on `target` and says so while they are over it. */
export function DropPlace({
  target,
  active,
  ...dropped
}: { target: RefObject<HTMLElement | null>; active: boolean } & Parameters<typeof useFileDrop>[2]) {
  const { t } = useTranslation("chat");
  if (!useFileDrop(target, active, dropped)) return null;
  return (
    <div className={styles.drop}>
      <Icon name="attach" />
      {t("files_drop")}
    </div>
  );
}
