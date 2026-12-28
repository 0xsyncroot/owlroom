import type { TFunction } from "i18next";
import { dateFormat } from "../../utils/intlFormats";
import type { IconName } from "../ui";
import { formatTime } from "./calendarFormat";
import { DAILY_AT_NINE, type Repeat } from "./repeat";

export type TemplateId = "pr" | "issues" | "deps" | "flaky" | "notes" | "lead";

/** A task to start from. Its name, what it is for and its prompt are the
 *  texts `template_<id>_…`. */
export interface TaskTemplate {
  id: TemplateId;
  icon: IconName;
  repeat: Repeat;
}

const workDays = (time: string): Repeat => ({ ...DAILY_AT_NINE, kind: "weekdays", time });
const everyWeek = (day: number, time: string): Repeat => ({ ...DAILY_AT_NINE, kind: "weekly", days: [day], time });

/** At different times, because each of them is a Claude of its own. */
export const TASK_TEMPLATES: readonly TaskTemplate[] = [
  { id: "pr", icon: "pull-request", repeat: workDays("09:00") },
  { id: "issues", icon: "issue", repeat: workDays("09:15") },
  { id: "deps", icon: "layers", repeat: everyWeek(1, "09:30") },
  { id: "flaky", icon: "experiment", repeat: everyWeek(1, "09:45") },
  { id: "notes", icon: "file-edit", repeat: everyWeek(5, "16:00") },
  { id: "lead", icon: "lead", repeat: workDays("22:00") },
];

/** "Monday to Friday, 9:00 AM" */
export function templateTime({ repeat }: TaskTemplate, t: TFunction<"scheduler">, lang: string): string {
  const [hour, minute] = repeat.time.split(":").map(Number);
  // 4 January 1970 was a Sunday.
  const day = new Date(1970, 0, 4 + repeat.days[0], hour, minute);
  const days =
    repeat.kind === "weekly" ? dateFormat(lang, { weekday: "long" }).format(day) : t("repeat_weekdays");
  return `${days}, ${formatTime(day.getTime(), lang)}`;
}
