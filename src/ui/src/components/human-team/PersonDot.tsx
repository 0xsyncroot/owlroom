import { personKey } from "../../stores/slices/claudeTeamSlice";
import { useAppStore } from "../../stores/useAppStore";
import { cx } from "../ui/cx";
import { hasPersonRing, personInitials, personStyle } from "./personColor";
import styles from "./PersonDot.module.css";

interface PersonDotProps {
  name: string;
  color: number | null | undefined;
  /** Left out: the one they have in the team. */
  emoji?: string;
  size?: 16 | 20;
  away?: boolean;
  className?: string;
}

/** A person at a glance: their colour with their emoji or initials. The name always stands next to
 *  it, so it is hidden from screen readers. */
export function PersonDot({ name, color, emoji, size = 20, away, className }: PersonDotProps) {
  const known = useAppStore((s) => s.personEmojis[personKey(name, color)]);
  const picture = emoji ?? known;
  return (
    <span
      className={cx(styles.dot, className)}
      style={personStyle(color)}
      data-size={size}
      data-ring={hasPersonRing(color) || undefined}
      data-away={away || undefined}
      data-emoji={picture ? true : undefined}
      aria-hidden
    >
      {picture || personInitials(name, size === 16 ? "one" : undefined)}
    </span>
  );
}
