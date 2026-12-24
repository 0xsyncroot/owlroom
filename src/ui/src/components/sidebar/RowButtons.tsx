import { useTranslation } from "react-i18next";
import type { RowMenuTarget } from "../../stores/slices/sessionListSlice";
import { Icon } from "../ui";
import { openRowMenuAt } from "./openRowMenu";
import styles from "./Sidebar.module.css";

/** "…" and "+" at the end of a row. A session's "…" is last, where it always
 *  shows on the open one; a project's "+" is last, where its list grows. */
export function RowButtons({
  name,
  menu,
  addLabel,
  onAdd,
}: {
  name: string;
  menu: RowMenuTarget;
  addLabel?: string;
  onAdd?: () => void;
}) {
  const { t } = useTranslation("sidebar");
  const more = (
    <button
      key="more"
      type="button"
      className={`${styles.iconBtn} ${styles.moreBtn}`}
      aria-label={t("session_menu_aria", { name })}
      aria-haspopup="menu"
      title={t("session_more")}
      onClick={(e) => openRowMenuAt(e, menu)}
    >
      <Icon name="more" size={14} />
    </button>
  );
  const add = onAdd && (
    <button
      key="add"
      type="button"
      className={`${styles.iconBtn} ${styles.addBtn}`}
      aria-label={addLabel}
      title={addLabel}
      onClick={(e) => {
        e.stopPropagation();
        onAdd();
      }}
    >
      <Icon name="add" size={14} />
    </button>
  );
  return <>{menu.kind === "session" ? [add, more] : [more, add]}</>;
}
