import { useId, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { ClaudeRetry } from "../../types/claudeSession";
import { useNow } from "../../hooks/useNow";
import { Icon, WorkingSign } from "../ui";
import { formatElapsedSeconds } from "../chat/chatHelpers";
import { useChatSurface, useHolderName } from "./chatSurface";
import { retryText, runningText, type Now } from "./now";
import type { WorkEntry } from "./turns";
import { useOpened } from "./useOpened";
import { WorkDetails, WorkRow } from "./WorkRow";
import { countWork, singleLabel, workLabel } from "./workSummary";
import styles from "./Work.module.css";

/** Nothing more to see than the line itself. */
const isAllSaid = (entry: WorkEntry) =>
  entry.kind === "task" || (entry.kind === "thinking" && !entry.text.trim());

/** One muted line that opens to what it sums up. The `last` one of the
 *  conversation opens upwards: below it is no room. */
function Folded({
  entries,
  last = false,
  children,
}: {
  entries: WorkEntry[];
  last?: boolean;
  children: ReactNode;
}) {
  const { hold } = useChatSurface();
  const [first] = entries;
  const [open, setOpen] = useOpened(`steps:${first.id}`);
  // What is read stays open when a second one makes this a list.
  const [, setFirstOpen] = useOpened(first.id);
  const bodyId = useId();
  const alone = entries.length === 1;
  if (alone && isAllSaid(first)) {
    return (
      <div className={styles.work}>
        <div className={styles.summary} data-static>
          {children}
        </div>
      </div>
    );
  }
  return (
    <div className={styles.work}>
      <button
        type="button"
        className={styles.summary}
        aria-expanded={open}
        aria-controls={open ? bodyId : undefined}
        onClick={(e) => {
          if (!last) hold(e.currentTarget);
          setOpen(!open);
          if (alone) setFirstOpen(!open);
        }}
      >
        {children}
        <Icon name="chevron-right" size={14} className={styles.chevron} />
      </button>
      {open && alone && <WorkDetails id={bodyId} entry={first} alone />}
      {open && !alone && (
        <ul id={bodyId} className={styles.list}>
          {entries.map((entry) => (
            <WorkRow key={entry.id} entry={entry} />
          ))}
        </ul>
      )}
    </div>
  );
}

/** What Claude did between two texts, and what came in meanwhile. */
export function Work({ entries }: { entries: WorkEntry[] }) {
  const { t, i18n } = useTranslation("chat");
  const counts = countWork(entries);
  const [first] = entries;
  const single = entries.length === 1 ? singleLabel(t, first) : null;
  return (
    <Folded entries={entries}>
      <span className={styles.summaryText} data-cut={single !== null || undefined}>
        {single ?? workLabel(t, i18n.language, counts)}
      </span>
      {counts.failed > 0 && !(single && first.kind === "task") && (
        <span className={styles.failed}>
          {single ? t("claude_chat_tool_failed") : t("claude_chat_failed", { count: counts.failed })}
        </span>
      )}
    </Folded>
  );
}

function Elapsed({ since }: { since: number }) {
  const now = useNow(true);
  const seconds = Math.max(0, Math.floor((now - since) / 1000));
  return <span className={styles.time}>{formatElapsedSeconds(seconds)}</span>;
}

/** The last line while Claude works or waits for somebody: always one line
 *  high, whatever it says. */
export function NowLine(props: { now: Now; retry?: ClaudeRetry | null } | { waits: string; since: number | null }) {
  const { t } = useTranslation("chat");
  const agent = useHolderName();
  const now = "now" in props ? props.now : null;
  const retry = "now" in props ? props.retry : null;
  const doing = "now" in props ? runningText(t, props.now.running) : { text: props.waits, more: 0 };
  const { text, more } = retry ? { text: retryText(t, agent, retry), more: 0 } : doing;
  const since = "now" in props ? props.now.since : props.since;
  const line = (
    <>
      {now ? <WorkingSign /> : <Icon name="clock" size={14} className={styles.rowGlyph} />}
      <span className={styles.summaryText} data-cut data-retry={!!retry || undefined} title={text}>
        {text}
      </span>
      {more > 0 && <span className={styles.time}>+{more}</span>}
      {since !== null && <Elapsed key={since} since={since} />}
    </>
  );
  if (now && now.steps.length > 0) {
    return (
      <Folded entries={now.steps} last>
        {line}
      </Folded>
    );
  }
  return (
    <div className={styles.work}>
      <div className={styles.summary} data-static>
        {line}
      </div>
    </div>
  );
}
