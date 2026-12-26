import { useState, type MouseEvent, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { cx } from "../../ui/cx";
import { Icon, type IconName } from "../../ui";
import { cutPath, FEW } from "./overviewModel";
import styles from "./Overview.module.css";

export function OverviewSection({
  title,
  count,
  aside,
  tools,
  children,
}: {
  title: string;
  /** Beside the title. */
  count?: number;
  /** At the right of the title. */
  aside?: ReactNode;
  /** Between the title and the rows. */
  tools?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className={styles.section} aria-label={title}>
      <div className={styles.head}>
        <h3 className={styles.title}>
          {title}
          {count !== undefined && <span className={styles.count}>{count}</span>}
        </h3>
        {aside}
      </div>
      {tools}
      <ul className={styles.rows}>{children}</ul>
    </section>
  );
}

interface OverviewRowProps {
  icon: ReactNode;
  children: ReactNode;
  /** At the right: a count, a time, a switch. */
  value?: ReactNode;
  title?: string;
  onClick?: () => void;
  onContextMenu?: (e: MouseEvent) => void;
  /** Why it can't be clicked now. Replaces the title. */
  off?: string | null;
  expanded?: boolean;
  /** A second button, shown on hover and focus. */
  action?: { icon: IconName; label: string; off?: string | null; onClick: () => void };
  inset?: boolean;
}

export function OverviewRow({
  icon,
  children,
  value,
  title,
  onClick,
  onContextMenu,
  off = null,
  expanded,
  action,
  inset,
}: OverviewRowProps) {
  const inside = (
    <>
      <span className={styles.icon}>{icon}</span>
      <span className={styles.text}>{children}</span>
      {value != null && <span className={styles.value}>{value}</span>}
    </>
  );
  return (
    <li className={cx(styles.item, inset && styles.inset)} onContextMenu={onContextMenu}>
      {onClick ? (
        <button
          type="button"
          className={styles.row}
          title={off ?? title}
          // Not `disabled`: the reason must be there for the keyboard too.
          aria-disabled={off ? true : undefined}
          aria-expanded={expanded}
          onClick={() => {
            if (!off) onClick();
          }}
        >
          {inside}
        </button>
      ) : (
        <div className={styles.row} title={title}>
          {inside}
        </div>
      )}
      {action && (
        <button
          type="button"
          className={styles.action}
          title={action.off ? `${action.label}: ${action.off}` : action.label}
          aria-label={action.label}
          aria-disabled={action.off ? true : undefined}
          onClick={() => {
            if (!action.off) action.onClick();
          }}
        >
          <Icon name={action.icon} size={14} />
        </button>
      )}
    </li>
  );
}

/** A path that loses its middle, never its end. */
export function PathText({ path }: { path: string }) {
  const { folder, name, end } = cutPath(path);
  return (
    <span className={styles.path}>
      {folder && <span className={styles.pathFolder}>{folder}</span>}
      {name && <span className={styles.pathName}>{name}</span>}
      <span className={styles.pathEnd}>{end}</span>
    </span>
  );
}

/** The first few of a list, and the row that shows the others. */
export function useFew<T>(
  items: readonly T[],
  few: readonly T[] = items.slice(0, FEW),
): { shown: readonly T[]; more: ReactNode } {
  const { t } = useTranslation(["panel", "chat"]);
  const [all, setAll] = useState(false);
  if (items.length <= few.length) return { shown: items, more: null };
  return {
    shown: all ? items : few,
    more: (
      <li className={styles.item}>
        <button
          type="button"
          className={styles.more}
          aria-expanded={all}
          onClick={() => setAll(!all)}
        >
          {all
            ? t("panel:show_less")
            : t("panel:show_more", { count: items.length - few.length })}
        </button>
      </li>
    ),
  };
}
