import type { TFunction } from "i18next";
import type { CostDetail, CostSource } from "../../../types/metrics";
import { formatCost } from "../../../utils/format";
import type { MetricDetailData } from "./types";
import { percent, usageDetailData } from "./usageDetail";

const SOURCE_KEYS = {
  reported: "detail_cost_source_reported",
  estimated: "detail_cost_source_estimated",
  mixed: "detail_cost_source_mixed",
} as const;

function sourceLabel(source: CostSource, t: TFunction<"dashboard">): string | null {
  return source === "none" ? null : t(SOURCE_KEYS[source]);
}

/** The Cost modal from a `CostDetail`. */
export function costDetailData(
  d: CostDetail,
  split: string,
  t: TFunction<"dashboard">,
  formatDate: (date: string) => string,
): MetricDetailData {
  const today = d.daily[d.daily.length - 1]?.value ?? 0;
  const usage = { ...d, total: d.totalUsd, noModel: d.noModelUsd };
  return usageDetailData(usage, split, t, {
    format: formatCost,
    formatDate,
    context: t("detail_context_today", { value: formatCost(today) }),
    notes:
      d.totalUsd > 0
        ? [
            t("detail_cost_note_sources", {
              reported: percent(d.reportedShare),
              estimated: percent(d.estimatedShare),
            }),
          ]
        : [],
    cells: (r) => ({
      models: r.models.length > 0 ? r.models.join(", ") : null,
      turns: r.turnCount,
      cost_source: sourceLabel(r.costSource, t),
      cost: r.costUsd,
    }),
    tableTitle: t("detail_cost_table_title"),
    rowsCappedNote: t("detail_cost_rows_capped", { shown: d.topSessions.rows.length, total: d.topSessions.total }),
    testId: "cost",
  });
}
