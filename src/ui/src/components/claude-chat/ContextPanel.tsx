import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeContextPart, ClaudeContextUse } from "../../types/claudeChat";
import { formatTokens } from "../chat/formatTokens";
import { ago } from "../claude-notes/notesModel";
import { IconButton } from "../shared/IconButton";
import { Icon } from "../ui";
import { colorOf, countOf, limitSteps, sortParts } from "./contextUse";
import type { ContextReportState } from "./useContextReport";
import styles from "./ContextMeter.module.css";

function Part({ part, limit }: { part: ClaudeContextPart; limit: number | null }) {
  const share = limit && !/\(deferred\)/i.test(part.name) ? part.tokens / limit : null;
  return (
    <li className={styles.row}>
      <span className={styles.color} style={{ background: colorOf(part.name) }} />
      <span className={styles.name}>{part.name}</span>
      <span>{formatTokens(part.tokens)}</span>
      <span className={styles.share}>{share === null ? "–" : `${(share * 100).toFixed(1)}%`}</span>
    </li>
  );
}

function List({ name, items }: { name: string; items: ClaudeContextPart[] }) {
  return (
    <details className={styles.list}>
      <summary className={styles.row}>
        <Icon name="chevron-right" size={12} />
        <span className={styles.name}>{name}</span>
        <span>{countOf(items)}</span>
      </summary>
      <ul>
        {items.map((item, i) => (
          <li key={i} className={styles.item} title={item.about}>
            <span className={styles.name}>{item.about?.includes("/") ? item.about : item.name}</span>
            <span>{formatTokens(item.tokens)}</span>
          </li>
        ))}
      </ul>
    </details>
  );
}

interface ContextPanelProps {
  workspaceId: string;
  context: ClaudeContextUse;
  asking: ContextReportState;
}

/** What `/context` says, without its terminal. */
export function ContextPanel({ workspaceId, context, asking }: ContextPanelProps) {
  const { t, i18n } = useTranslation("chat");
  const { why, state, ask, setLimit } = asking;
  const isRemote = useAppStore(
    (s) => !!s.workspaces.find(({ id }) => id === workspaceId)?.remote_connection_id,
  );
  const [openedAt] = useState(() => Date.now());
  const { used, limit, report } = context;
  const { filled, room, deferred } = report ? sortParts(report) : { filled: [], room: [], deferred: [] };

  let says = "";
  if (state === "asking") says = t("claude_context_asking");
  else if (state === "failed") says = t("claude_context_failed");
  else if (report) {
    const when = ago(report.at_ms, Math.max(openedAt, report.at_ms), i18n.language);
    says = t("claude_context_updated", { when });
  } else if (why) {
    says = t(why === "not-running" ? "claude_context_not_running" : "claude_context_later");
  }

  return (
    <div className={styles.panel} role="dialog" aria-label={t("claude_context")}>
      <h3 className={styles.title}>{t("claude_context")}</h3>
      <div className={styles.total}>
        <strong>
          {limit
            ? t("claude_context_used", { percent: Math.round(((used ?? 0) / limit) * 100) })
            : t("claude_context_tokens", { used: formatTokens(used ?? 0) })}
        </strong>
        {limit && <span>{`${formatTokens(used ?? 0)} / ${formatTokens(limit)}`}</span>}
      </div>
      {limit && (
        <div className={styles.bar}>
          {filled.map(({ name, tokens }) => (
            <span key={name} style={{ width: `${(tokens / limit) * 100}%`, background: colorOf(name) }} />
          ))}
        </div>
      )}
      {limit && !isRemote && (
        <>
          <label className={styles.total}>
            {t("claude_context_compact_at")}
            <select
              className={styles.select}
              value={limit}
              disabled={why !== null}
              onChange={(e) => setLimit(e.target.value)}
            >
              <option value="auto">{t("claude_context_auto")}</option>
              {limitSteps(limit).map((step) => (
                <option key={step} value={step}>{formatTokens(step)}</option>
              ))}
            </select>
          </label>
          <p className={styles.hint}>{t("claude_context_compact_hint")}</p>
        </>
      )}
      {[filled, room, deferred].map(
        (parts, i) =>
          parts.length > 0 && (
            <ul key={i} className={styles.parts}>
              {parts.map((part) => (
                <Part key={part.name} part={part} limit={limit ?? report?.limit ?? null} />
              ))}
            </ul>
          ),
      )}
      {report?.lists.map((list) => <List key={list.name} {...list} />)}
      <div className={styles.state} role="status">
        <span>{says}</span>
        <IconButton tooltip={t("claude_context_refresh")} disabled={why !== null || state === "asking"} onClick={ask}>
          <Icon name="refresh" size={14} />
        </IconButton>
      </div>
    </div>
  );
}
