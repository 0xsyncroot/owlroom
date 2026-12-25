import { cx } from "../ui/cx";
import { hasPersonRing, personInitials, personStyle } from "./personColor";
import styles from "./PersonDot.module.css";

interface PersonDotProps {
  name: string;
  color: number | null | undefined;
  size?: 16 | 20;
  away?: boolean;
  className?: string;
}

/** A person at a glance: colour and initials. The name always stands next to
 *  it, so it is hidden from screen readers. */
export function PersonDot({ name, color, size = 20, away, className }: PersonDotProps) {
  return (
    <span
      className={cx(styles.dot, className)}
      style={personStyle(color)}
      data-size={size}
      data-ring={hasPersonRing(color) || undefined}
      data-away={away || undefined}
      aria-hidden
    >
      {personInitials(name, size === 16 ? "one" : undefined)}
    </span>
  );
}
