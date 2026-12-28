import type { TFunction } from "i18next";
import type { TokensDetail } from "../../../types/metrics";
import { formatTokens } from "../../chat/formatTokens";
import type { MetricDetailData } from "./types";
import { percent, usageDetailData } from "./usageDetail";

interface Prompt {
  inputTokens: number;
  cacheReadTokens: number;
  cacheCreationTokens: number;
}

/** How much of what was sent came from the cache, as the tile counts it.
 *  Null when nothing was sent. */
function cachedShare(p: Prompt): number | null {
  const sent = p.inputTokens + p.cacheReadTokens + p.cacheCreationTokens;
  return sent > 0 ? p.cacheReadTokens / sent : null;
}

/** The Tokens modal from a `TokensDetail`. */
export function tokensDetailData(
  d: TokensDetail,
  split: string,
  t: TFunction<"dashboard">,
  formatDate: (date: string) => string,
): MetricDetailData {
  const share = cachedShare(d);
  const cached = share === null ? "" : t("tile_tokens_cached", { percent: Math.round(share * 100) });
  const usage = { ...d, total: d.totalTokens, noModel: d.noModelTokens };
  return usageDetailData(usage, split, t, {
    format: formatTokens,
    formatDate,
    context:
      t("tile_tokens_context", { input: formatTokens(d.inputTokens), output: formatTokens(d.outputTokens) }) + cached,
    notes:
      d.cacheReadTokens + d.cacheCreationTokens > 0
        ? [
            t("detail_tokens_note_cache", {
              read: formatTokens(d.cacheReadTokens),
              written: formatTokens(d.cacheCreationTokens),
            }),
          ]
        : [],
    cells: (r) => {
      const share = cachedShare(r);
      return {
        input: r.inputTokens,
        output: r.outputTokens,
        cached: share === null ? null : percent(share),
      };
    },
    tableTitle: t("detail_tokens_table_title"),
    rowsCappedNote: t("detail_tokens_rows_capped", {
      shown: d.topSessions.rows.length,
      total: d.topSessions.total,
    }),
    testId: "tokens",
  });
}
