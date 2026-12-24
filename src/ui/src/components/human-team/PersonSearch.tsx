import { useTranslation } from "react-i18next";
import type { TeamMember } from "../../types/claudeTeam";
import { anyPersonLabel } from "../claude-session/people";
import { foldText } from "../claude-session/sentPrompts";
import { Icon } from "../ui";
import { cx } from "../ui/cx";
import styles from "./PersonSearch.module.css";

interface PersonSearchProps {
  value: string;
  onChange: (value: string) => void;
  className?: string;
}

export function PersonSearch({ value, onChange, className }: PersonSearchProps) {
  const { t } = useTranslation("panel");
  return (
    <div className={cx(styles.search, className)}>
      <Icon name="search" size={14} className={styles.icon} />
      <input
        type="search"
        className={styles.input}
        value={value}
        placeholder={t("team_search")}
        aria-label={t("team_search")}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing) return;
          // In a form, Enter would send it off.
          if (e.key === "Enter") e.preventDefault();
          if (e.key !== "Escape" || !value) return;
          // Not for the dialog around it or the app.
          e.preventDefault();
          e.stopPropagation();
          onChange("");
        }}
      />
    </div>
  );
}

/** Those whose name or role has `query` in it, without accents. */
export function usePeopleFound(people: readonly TeamMember[], query: string): readonly TeamMember[] {
  const { t } = useTranslation("chat");
  const words = foldText(query.trim());
  if (!words) return people;
  return people.filter((member) => foldText(anyPersonLabel(t, member)).includes(words));
}
