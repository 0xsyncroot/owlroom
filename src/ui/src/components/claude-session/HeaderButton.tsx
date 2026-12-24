import type { ComponentPropsWithRef } from "react";
import { Button, Icon, type IconName } from "../ui";
import { cx } from "../ui/cx";
import styles from "./ClaudeSessionHeader.module.css";

interface HeaderButtonProps extends Omit<ComponentPropsWithRef<"button">, "title"> {
  icon: IconName;
  /** Its name and tooltip. */
  label: string;
  /** What it opens is open, or what it turns on is on. */
  on?: boolean;
}

/** A button of the header: an icon, and a word only next to a state. */
export function HeaderButton({ icon, label, on, className, children, ...rest }: HeaderButtonProps) {
  return (
    <Button
      variant="ghost"
      size="sm"
      aria-label={label}
      data-tooltip={on ? undefined : label}
      data-tooltip-placement="bottom"
      data-on={on || undefined}
      className={cx(styles.iconButton, className)}
      {...rest}
    >
      <Icon name={icon} />
      {children}
    </Button>
  );
}
