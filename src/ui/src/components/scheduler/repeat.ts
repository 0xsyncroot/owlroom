/** How a task repeats, as the dialog offers it, and the cron expression that
 *  the scheduler keeps. */
export type RepeatKind = "minutes" | "hours" | "daily" | "weekdays" | "weekly" | "custom";

export interface Repeat {
  kind: RepeatKind;
  /** Every so many minutes or hours. */
  every: number;
  /** "09:00", on the clock of this computer. For `hours` only its minute. */
  time: string;
  /** For `weekly`: 0 is Sunday. In ascending order, never empty. */
  days: number[];
  /** For `custom`. */
  expr: string;
}

/** Steps that divide an hour or a day: only those repeat evenly in cron. */
export const MINUTE_STEPS = [5, 10, 15, 20, 30];
export const HOUR_STEPS = [1, 2, 3, 4, 6, 8, 12];
const WORK_DAYS = [1, 2, 3, 4, 5];

export const DAILY_AT_NINE: Repeat = {
  kind: "daily",
  every: 1,
  time: "09:00",
  days: WORK_DAYS,
  expr: "",
};

export function cronFromRepeat(repeat: Repeat): string {
  if (repeat.kind === "custom") return repeat.expr.trim();
  if (repeat.kind === "minutes") return `*/${repeat.every} * * * *`;
  const [hour, minute] = repeat.time.split(":").map(Number);
  // A time that is being typed.
  if (!Number.isInteger(hour) || !Number.isInteger(minute)) return "";
  switch (repeat.kind) {
    case "hours":
      return `${minute} ${repeat.every === 1 ? "*" : `*/${repeat.every}`} * * *`;
    case "daily":
      return `${minute} ${hour} * * *`;
    case "weekdays":
      return `${minute} ${hour} * * 1-5`;
    case "weekly":
      return `${minute} ${hour} * * ${repeat.days.join(",")}`;
  }
}

/** `custom` for everything the dialog has no words for. */
export function repeatFromCron(expr: string): Repeat {
  const custom: Repeat = { ...DAILY_AT_NINE, kind: "custom", expr };
  const fields = expr.trim().split(/\s+/);
  if (fields.length !== 5 || fields[2] !== "*" || fields[3] !== "*") return custom;
  const [minute, hour, , , weekday] = fields;
  const step = (field: string) => Number(/^\*\/(\d+)$/.exec(field)?.[1] ?? 0);

  if (hour === "*" && weekday === "*" && MINUTE_STEPS.includes(step(minute))) {
    return { ...DAILY_AT_NINE, kind: "minutes", every: step(minute) };
  }
  const at = numberUpTo(minute, 59);
  if (at === null) return custom;
  const every = hour === "*" ? 1 : step(hour);
  if (weekday === "*" && HOUR_STEPS.includes(every)) {
    return { ...DAILY_AT_NINE, kind: "hours", every, time: clock(0, at) };
  }
  const hourOfDay = numberUpTo(hour, 23);
  const days = daysOf(weekday);
  if (hourOfDay === null || days === null) return custom;
  const time = clock(hourOfDay, at);
  if (days.length === 7) return { ...DAILY_AT_NINE, kind: "daily", time };
  if (days.join() === WORK_DAYS.join()) return { ...DAILY_AT_NINE, kind: "weekdays", time };
  return { ...DAILY_AT_NINE, kind: "weekly", time, days };
}

function clock(hour: number, minute: number): string {
  return `${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}`;
}

function numberUpTo(field: string, max: number): number | null {
  return /^\d{1,2}$/.test(field) && Number(field) <= max ? Number(field) : null;
}

/** "*", "1-5", "1,3,5" and mixes of them. 7 is Sunday too. */
function daysOf(field: string): number[] | null {
  if (field === "*") return [0, 1, 2, 3, 4, 5, 6];
  const days = new Set<number>();
  for (const part of field.split(",")) {
    const range = /^([0-7])(?:-([0-7]))?$/.exec(part);
    if (!range) return null;
    const first = Number(range[1]);
    const last = Number(range[2] ?? range[1]);
    if (last < first) return null;
    for (let day = first; day <= last; day++) days.add(day % 7);
  }
  return [...days].sort((a, b) => a - b);
}
