import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../ui";
import { cx } from "../ui/cx";
import { dateFormat } from "../../utils/intlFormats";
import { useDismiss } from "../claude-session/useDismiss";
import { useEscapeFirst } from "../modals/Modal";
import { addDays, startOfDay } from "./calendarModel";
import { formatDay } from "./calendarFormat";
import styles from "./DayPicker.module.css";

const WEEKS = 6;
const PANEL_WIDTH = 252;
const PANEL_HEIGHT = 268;
const MARGIN = 8;
const STEPS: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 };

interface DayPickerProps {
  /** Local midnight. */
  day: Date;
  onChange: (day: Date) => void;
  /** Nothing before today can be picked. */
  today: Date;
  label: string;
}

/** 0 is Sunday. As the system has it, else Monday. `navigator.language` is no
 *  valid name on every system ("c" on Linux without a language). */
function firstDayOfWeek(): number {
  const { locale: name } = new Intl.DateTimeFormat().resolvedOptions();
  const locale = new Intl.Locale(name) as Intl.Locale & {
    getWeekInfo?: () => { firstDay: number };
    weekInfo?: { firstDay: number };
  };
  return (locale.getWeekInfo?.() ?? locale.weekInfo)?.firstDay ?? 1;
}

const sameDay = (a: Date, b: Date) => a.getTime() === b.getTime();
const monthOf = (day: Date) => new Date(day.getFullYear(), day.getMonth(), 1);

/** A day in the look of the app: the system's own calendar can't be styled. */
export function DayPicker({ day, onChange, today, label }: DayPickerProps) {
  const { t, i18n } = useTranslation("scheduler");
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const grid = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<{ left: number; top: number } | null>(null);
  /** Where the arrow keys are; its month is the one shown. */
  const [at, setAt] = useState(day);
  const open = place !== null;

  const close = () => setPlace(null);
  useDismiss(box, open ? close : null);
  useEscapeFirst(
    open
      ? () => {
          close();
          button.current?.focus();
        }
      : null,
  );

  // Follows the arrow keys, also into another month.
  useEffect(() => {
    if (open) grid.current?.querySelector<HTMLElement>('[tabindex="0"]')?.focus();
  }, [open, at]);

  const month = monthOf(at);
  const days = useMemo(() => {
    const first = monthOf(at);
    const lead = (first.getDay() - (firstDayOfWeek() % 7) + 7) % 7;
    return Array.from({ length: WEEKS * 7 }, (_, i) => addDays(first, i - lead));
  }, [at]);

  const show = () => {
    const rect = button.current?.getBoundingClientRect();
    if (!rect) return;
    const below = rect.bottom + 4;
    const fits = below + PANEL_HEIGHT + MARGIN <= window.innerHeight;
    setAt(day);
    setPlace({
      left: Math.max(MARGIN, Math.min(rect.left, window.innerWidth - PANEL_WIDTH - MARGIN)),
      top: fits ? below : Math.max(MARGIN, rect.top - PANEL_HEIGHT - 4),
    });
  };
  const go = (to: Date) => setAt(to < today ? today : to);
  const pick = (to: Date) => {
    onChange(to);
    close();
    button.current?.focus();
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const step = STEPS[e.key];
    if (step) go(addDays(at, step));
    else if (e.key === "PageUp" || e.key === "PageDown") {
      const by = e.key === "PageUp" ? -1 : 1;
      // The last day of a shorter month, not some day of the one after it.
      const last = new Date(at.getFullYear(), at.getMonth() + by + 1, 0).getDate();
      go(new Date(at.getFullYear(), at.getMonth() + by, Math.min(at.getDate(), last)));
    } else return;
    e.preventDefault();
  };

  const lang = i18n.language;
  return (
    <div ref={box} className={styles.box}>
      <button
        ref={button}
        type="button"
        className={styles.field}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={`${label}: ${formatDay(day, lang)}`}
        onClick={() => (open ? close() : show())}
      >
        <span>{sameDay(day, today) ? `${t("nav_today")}, ${formatDay(day, lang)}` : formatDay(day, lang)}</span>
        <Icon name="chevron-down" size={14} />
      </button>
      {place && (
        <div className={styles.panel} style={place} role="dialog" aria-label={label}>
          <div className={styles.head}>
            <button
              type="button"
              className={styles.turn}
              aria-label={t("nav_prev")}
              disabled={month <= today}
              onClick={() => go(addDays(month, -1))}
            >
              <Icon name="chevron-left" size={14} />
            </button>
            <span className={styles.month} aria-live="polite">
              {dateFormat(lang, { month: "long", year: "numeric" }).format(month)}
            </span>
            <button
              type="button"
              className={styles.turn}
              aria-label={t("nav_next")}
              onClick={() => go(new Date(month.getFullYear(), month.getMonth() + 1, 1))}
            >
              <Icon name="chevron-right" size={14} />
            </button>
          </div>
          <div ref={grid} className={styles.grid} onKeyDown={onKeyDown}>
            {days.slice(0, 7).map((d) => (
              <span key={d.getDay()} className={styles.weekday} aria-hidden="true">
                {dateFormat(lang, { weekday: "short" }).format(d)}
              </span>
            ))}
            {days.map((d) => (
              <button
                key={d.getTime()}
                type="button"
                className={cx(
                  styles.day,
                  d.getMonth() !== month.getMonth() && styles.outside,
                  sameDay(d, today) && styles.today,
                )}
                aria-pressed={sameDay(d, day)}
                aria-label={dateFormat(lang, { dateStyle: "full" }).format(d)}
                tabIndex={sameDay(d, at) ? 0 : -1}
                disabled={d < today}
                onClick={() => pick(startOfDay(d.getTime()))}
              >
                {d.getDate()}
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
