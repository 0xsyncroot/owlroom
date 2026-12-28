import type { ComponentPropsWithRef } from "react";
import { cx } from "./cx";
import { Icon } from "./Icon";
import styles from "./Select.module.css";

export interface SelectProps extends ComponentPropsWithRef<"select"> {
  /** Words to show instead of a field, only as wide as they are. */
  quiet?: string;
}

/** The system's own menu in a field that shows that it opens. */
export function Select({ className, children, quiet, ...rest }: SelectProps) {
  return (
    <span className={cx(styles.box, quiet !== undefined && styles.quiet, className)}>
      {quiet !== undefined && <span aria-hidden="true">{quiet}</span>}
      <select className={styles.select} {...rest}>
        {children}
      </select>
      <span className={styles.sign}>
        <Icon name="chevron-down" size={14} />
      </span>
    </span>
  );
}
