import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { previewCronRuns } from "../../services/tauri";
import { dateFormat } from "../../utils/intlFormats";
import { Button, SegmentedControl, Select, ToggleChip } from "../ui";
import shared from "../modals/shared.module.css";
import { addDays, startOfDay } from "./calendarModel";
import { formatDayTime } from "./calendarFormat";
import { DayPicker } from "./DayPicker";
import { HOUR_STEPS, MINUTE_STEPS, cronFromRepeat, type Repeat, type RepeatKind } from "./repeat";
import { formatCountdown } from "./schedulerModel";
import { useMinuteNow } from "./useScheduleCalendar";
import styles from "./WhenField.module.css";

const TYPING_MS = 200;
const REPEATS: RepeatKind[] = ["minutes", "hours", "daily", "weekdays", "weekly", "custom"];
/** Monday first; 0 is Sunday. */
const WEEK = [1, 2, 3, 4, 5, 6, 0];

/** "2026-12-28T09:05", on the clock of this computer. */
export function localDateTime(d: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

interface WhenFieldProps {
  repeats: boolean;
  onRepeatsChange: (repeats: boolean) => void;
  /** See `localDateTime`. The time is empty while it is being typed. */
  at: string;
  onAtChange: (at: string) => void;
  repeat: Repeat;
  onRepeatChange: (repeat: Repeat) => void;
}

/** When a task runs: once, or again and again. */
export function WhenField({ repeats, onRepeatsChange, at, onAtChange, repeat, onRepeatChange }: WhenFieldProps) {
  const { t } = useTranslation("scheduler");
  return (
    <div className={shared.field}>
      <div className={styles.head}>
        <span>{t("when_label")}</span>
        <SegmentedControl
          aria-label={t("when_label")}
          value={repeats ? "repeat" : "once"}
          onChange={(value) => onRepeatsChange(value === "repeat")}
          options={[
            { value: "once", label: t("type_wakeup") },
            { value: "repeat", label: t("when_repeat") },
          ]}
        />
      </div>
      {repeats ? <Again repeat={repeat} onChange={onRepeatChange} /> : <Once at={at} onChange={onAtChange} />}
      <div className={shared.smallHint}>{t("when_clock_hint")}</div>
    </div>
  );
}

function Once({ at, onChange }: { at: string; onChange: (at: string) => void }) {
  const { t, i18n } = useTranslation("scheduler");
  const now = useMinuteNow();
  const [day, time] = at.split("T");
  const when = new Date(at).getTime();
  const lang = i18n.language;
  const tomorrow = addDays(startOfDay(now), 1);
  tomorrow.setHours(9);
  const later = (minutes: number) => () => onChange(localDateTime(new Date(Date.now() + minutes * 60_000)));

  return (
    <>
      <div className={styles.row}>
        <DayPicker
          label={t("when_day")}
          day={new Date(`${day}T00:00`)}
          today={startOfDay(now)}
          onChange={(d) => onChange(`${localDateTime(d).split("T")[0]}T${time}`)}
        />
        <TimeInput value={time} onChange={(value) => onChange(`${day}T${value}`)} />
      </div>
      <div className={styles.quick}>
        <Button size="sm" onClick={later(15)}>{t("when_in_15_minutes")}</Button>
        <Button size="sm" onClick={later(60)}>{t("when_in_1_hour")}</Button>
        <Button size="sm" onClick={() => onChange(localDateTime(tomorrow))}>{t("when_tomorrow")}</Button>
      </div>
      <Summary>
        {Number.isNaN(when)
          ? ""
          : when <= now
            ? t("when_passed")
            : t("when_runs", {
                when: formatDayTime(when, lang),
                left: t("in_time", { time: formatCountdown(new Date(when).toISOString(), now) }),
              })}
      </Summary>
    </>
  );
}

function Again({ repeat, onChange }: { repeat: Repeat; onChange: (repeat: Repeat) => void }) {
  const { t, i18n } = useTranslation("scheduler");
  const lang = i18n.language;
  const cron = cronFromRepeat(repeat);
  const runs = useNextRuns(cron);
  const change = (part: Partial<Repeat>) => onChange({ ...repeat, ...part });

  const pickKind = (kind: RepeatKind) => {
    const steps = kind === "minutes" ? MINUTE_STEPS : kind === "hours" ? HOUR_STEPS : null;
    const every = steps && !steps.includes(repeat.every) ? (kind === "minutes" ? 15 : 1) : repeat.every;
    // Whoever goes on by hand starts from what was chosen.
    change({ kind, every, expr: kind === "custom" ? cron : repeat.expr });
  };
  const toggleDay = (day: number, on: boolean) => {
    const days = on ? [...repeat.days, day].sort((a, b) => a - b) : repeat.days.filter((d) => d !== day);
    if (days.length > 0) change({ days });
  };
  // 4 January 1970 was a Sunday.
  const dayName = (day: number) => dateFormat(lang, { weekday: "short" }).format(new Date(1970, 0, 4 + day));

  return (
    <>
      <div className={styles.row}>
        <Select
          aria-label={t("when_how_often")}
          value={repeat.kind}
          onChange={(e) => pickKind(e.target.value as RepeatKind)}
        >
          {REPEATS.map((kind) => (
            <option key={kind} value={kind}>{t(`repeat_${kind}`)}</option>
          ))}
        </Select>
        {repeat.kind === "minutes" && (
          <Select
            aria-label={t("repeat_minutes")}
            value={repeat.every}
            onChange={(e) => change({ every: Number(e.target.value) })}
          >
            {MINUTE_STEPS.map((n) => (
              <option key={n} value={n}>{t("every_minutes", { n })}</option>
            ))}
          </Select>
        )}
        {repeat.kind === "hours" && (
          <Select
            aria-label={t("repeat_hours")}
            value={repeat.every}
            onChange={(e) => change({ every: Number(e.target.value) })}
          >
            {HOUR_STEPS.map((n) => (
              <option key={n} value={n}>{t("every_hours", { count: n })}</option>
            ))}
          </Select>
        )}
        {(repeat.kind === "daily" || repeat.kind === "weekdays" || repeat.kind === "weekly") && (
          <TimeInput value={repeat.time} onChange={(time) => change({ time })} />
        )}
        {repeat.kind === "custom" && (
          <input
            className={`${shared.input} ${styles.cron}`}
            type="text"
            aria-label={t("cron_expr_label")}
            value={repeat.expr}
            onChange={(e) => change({ expr: e.target.value })}
            placeholder="0 9 * * 1-5"
            spellCheck={false}
          />
        )}
      </div>
      {repeat.kind === "weekly" && (
        <div className={styles.quick} role="group" aria-label={t("repeat_weekly")}>
          {WEEK.map((day) => (
            <ToggleChip key={day} pressed={repeat.days.includes(day)} onPressedChange={(on) => toggleDay(day, on)}>
              {dayName(day)}
            </ToggleChip>
          ))}
        </div>
      )}
      {repeat.kind === "custom" && <div className={shared.smallHint}>{t("cron_expr_hint")}</div>}
      <Summary>
        {runs === null
          ? ""
          : runs.length === 0
            ? t("when_never")
            : t("when_next", { runs: runs.map((run) => formatDayTime(Date.parse(run), lang)).join(" · ") })}
      </Summary>
    </>
  );
}

function Summary({ children }: { children: string }) {
  return (
    <div className={styles.summary} role="status">
      {children}
    </div>
  );
}

/** Typed, on the 12 or 24 hours that the system has. */
function TimeInput({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const { t } = useTranslation("scheduler");
  return (
    <input
      className={`${shared.input} ${styles.time}`}
      type="time"
      aria-label={t("when_time")}
      value={value}
      onChange={(e) => onChange(e.target.value)}
    />
  );
}

/** What the scheduler itself makes of the expression. Null until it is known. */
function useNextRuns(cron: string): string[] | null {
  const [known, setKnown] = useState<{ cron: string; runs: string[] } | null>(null);
  useEffect(() => {
    if (!cron) return;
    let stale = false;
    const timer = setTimeout(() => {
      previewCronRuns(cron)
        .then((runs) => !stale && setKnown({ cron, runs }))
        .catch(() => {});
    }, TYPING_MS);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [cron]);
  return known?.cron === cron ? known.runs : null;
}
