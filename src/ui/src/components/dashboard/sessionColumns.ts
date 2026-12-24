import type { AppState } from "../../stores/useAppStore";
import type { SessionRow } from "./sessionRows";

/** The parts of a row, from left to right. */
const WIDTHS = {
  state: "124px",
  name: "minmax(100px, 1.7fr)",
  activity: "minmax(96px, 2.4fr)",
  company: "minmax(64px, 0.9fr)",
  where: "minmax(80px, 1.3fr)",
  changes: "104px",
  pr: "60px",
  time: "52px",
  cost: "60px",
  menu: "28px",
} as const;

/** In a narrow list. The line changes and the pull request are in
 *  the session, too: they go. */
const NARROW: Partial<Record<keyof typeof WIDTHS, string>> = {
  state: "96px",
  name: "minmax(120px, 1.9fr)",
  activity: "minmax(96px, 1.9fr)",
  changes: "",
  pr: "",
  time: "48px",
  cost: "52px",
};

/** Room to read "Hung · DESKTOP…" on a session of a paired machine. */
const COMPANY_WITH_MACHINE = "minmax(150px, 1.4fr)";

export type SessionColumn = keyof typeof WIDTHS;
const ALL = Object.keys(WIDTHS) as SessionColumn[];

type Store = Pick<
  AppState,
  | "claudeSessions"
  | "lastMessages"
  | "toolActivities"
  | "workspaceMetrics"
  | "scmSummary"
>;

function hasValue(column: SessionColumn, row: SessionRow, s: Store): boolean {
  const { sessionId: id, workspaceId } = row;
  switch (column) {
    case "activity":
      return (
        !!(row.need || row.problem || row.prompt) ||
        !!(id && (s.lastMessages[id] || s.toolActivities[id]?.length || s.claudeSessions[id]?.step)) ||
        !!s.lastMessages[workspaceId]
      );
    case "company":
      return !!(row.people || row.shared || row.machine);
    case "changes": {
      const { additions = 0, deletions = 0 } = s.workspaceMetrics[workspaceId] ?? {};
      return additions > 0 || deletions > 0;
    }
    case "pr":
      return !!s.scmSummary[workspaceId]?.hasPr;
    case "time":
      return row.sinceMs !== null;
    default:
      return true;
  }
}

/** The columns that say something in at least one row, with commas between
 *  them: an equal text redraws nothing. */
export function columnsOf(
  rows: readonly SessionRow[],
  s: Store,
  { repo, cost }: { repo: boolean; cost: boolean },
): string {
  return ALL.filter((column) => {
    if (column === "cost") return cost;
    if (column === "where") return repo || rows.some((row) => row.branch);
    return rows.some((row) => hasValue(column, row, s));
  }).join(",");
}

export const columnList = (columns: string) => columns.split(",") as SessionColumn[];

export function gridTemplate(columns: string, narrow = false, machines = false): string {
  return columnList(columns)
    .map((column) => {
      if (narrow) return NARROW[column] ?? WIDTHS[column];
      return column === "company" && machines ? COMPANY_WITH_MACHINE : WIDTHS[column];
    })
    .filter(Boolean)
    .join(" ");
}

/** A folder's cost is told once, by its first session in the list: it is not
 *  known by session. */
export function costByRow(
  rows: readonly SessionRow[],
  costs: Readonly<Record<string, number>> | null,
): ReadonlyMap<string, number> {
  const holder = new Map<string, SessionRow>();
  for (const row of rows) {
    const cost = costs?.[row.workspaceId] ?? 0;
    if (cost > 0 && (row.main || !holder.has(row.workspaceId))) holder.set(row.workspaceId, row);
  }
  return new Map([...holder.values()].map((row) => [row.id, costs![row.workspaceId]]));
}
