import type { TFunction } from "i18next";
import type { DailyPoint, RepoSplit, RowList, UsageSessionRow } from "../../../types/metrics";
import { DetailNote, ShareList } from "./DetailSections";
import { backendName } from "./sessionsDetail";
import { mergeRemovedRepos, repoSeriesKey, rowTarget, sessionRowName } from "./sessionRows";
import { splitStack } from "./splitSeries";
import type { CellValue, DetailRow, MetricDetailData } from "./types";

/** Smaller than this is noise of adding up, not spend. */
const EPSILON = 1e-6;

/** What the Cost and Tokens details have in common. */
interface Usage {
  total: number;
  /** The part that no model is known for. */
  noModel: number;
  firstTurnUsageDate: string | null;
  daily: DailyPoint<number>[];
  repositories: RepoSplit<number>[];
  topSessions: RowList<UsageSessionRow>;
}

interface Texts {
  format: (v: number) => string;
  formatDate: (date: string) => string;
  /** Stands before the average. */
  context: string;
  /** How the numbers are made, before the line about what has no model. */
  notes: readonly string[];
  cells: (r: UsageSessionRow) => Record<string, CellValue>;
  tableTitle: string;
  rowsCappedNote: string;
  testId: string;
}

export const percent = (share: number) => `${Math.round(Math.max(0, Math.min(1, share)) * 100)}%`;

/**
 * The chart, list and sections of the Cost and Tokens modals. Each day stacks
 * by the split; whatever the split doesn't cover (turns from before per-turn
 * usage was recorded, deleted workspaces, a blank key) is one labelled series,
 * "No model recorded" when splitting by model.
 */
export function usageDetailData(
  d: Usage,
  split: string,
  t: TFunction<"dashboard">,
  texts: Texts,
): MetricDetailData {
  const { format } = texts;
  const repos = mergeRemovedRepos(d.repositories, (a, b) => a + b);
  const repoName = new Map(repos.map((r) => [r.repositoryId, r.name]));
  const label = (key: string) => {
    if (split === "repository") return repoName.get(key) ?? t("detail_cost_repo_removed");
    return split === "backend" ? backendName(key) : key;
  };
  const stack = splitStack(
    d.daily,
    (v) => v,
    {
      label,
      unplaced: split === "model" ? t("detail_cost_series_no_model") : t("detail_cost_series_unrecorded"),
      other: t("detail_series_other"),
    },
    split === "repository" ? repoSeriesKey(d.repositories) : undefined,
  );

  const average = d.daily.length > 0 ? d.total / d.daily.length : 0;
  const averageLabel = t("detail_cost_average", { value: format(average) });
  const notes = [...texts.notes];
  if (d.noModel > EPSILON) {
    const amount = format(d.noModel);
    notes.push(
      d.firstTurnUsageDate
        ? t("detail_cost_note_no_model", { amount, date: texts.formatDate(d.firstTurnUsageDate) })
        : t("detail_cost_note_no_model_undated", { amount }),
    );
  }

  const row = (r: UsageSessionRow): DetailRow => ({
    id: r.id,
    ...rowTarget(r, { deleted: t("detail_cost_hint_deleted"), unlinked: t("detail_cost_hint_deleted") }),
    days: r.days,
    cells: {
      session: sessionRowName(r) ?? t("detail_cost_workspace_deleted"),
      repository: r.repositoryName ?? t("detail_cost_repo_removed"),
      ...texts.cells(r),
    },
  });

  return {
    value: format(d.total),
    context: [texts.context, ...(d.daily.length > 0 ? [averageLabel] : [])],
    ...stack,
    marker: d.firstTurnUsageDate ? { date: d.firstTurnUsageDate, label: t("detail_cost_marker") } : undefined,
    average: d.daily.length > 0 ? { value: average, label: averageLabel } : undefined,
    rows: d.topSessions.rows.map(row),
    rowTotal: d.topSessions.total,
    rowsCappedNote: texts.rowsCappedNote,
    tableTitle: texts.tableTitle,
    afterTable: (
      <>
        {repos.length > 0 && (
          <ShareList
            testId={`${texts.testId}-repos`}
            title={t("detail_cost_repos_title")}
            items={repos.map((r) => ({
              key: r.repositoryId,
              label: r.name ?? t("detail_cost_repo_removed"),
              value: `${format(r.value)} · ${percent(r.share)}`,
              share: r.share,
            }))}
          />
        )}
        {notes.length > 0 && (
          <DetailNote testId={`${texts.testId}-note`} title={t("detail_cost_note_title")} lines={notes} />
        )}
      </>
    ),
  };
}
