import { memo, useId, useMemo, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { relativizePath } from "../../hooks/toolSummary";
import type { ClaudeTaskEntry, ClaudeToolEntry } from "../../types/claudeChat";
import { Icon, type IconName } from "../ui";
import { formatDurationMs } from "../chat/chatHelpers";
import { parseMcpToolName } from "../chat/mcpToolName";
import { toolGlyphName } from "../chat/toolGlyph";
import { ClaudeProse } from "./ClaudeProse";
import { useChatSurface } from "./chatSurface";
import { Churn, editOf, PeerCard, ToolCard } from "./ToolCard";
import type { WorkEntry } from "./turns";
import { useOpened } from "./useOpened";
import { sentMessage, singleLabel, titleOf, workKind } from "./workSummary";
import styles from "./Work.module.css";

/** One of several things Claude did or got. Opens to what went in and what
 *  came out. */
export const WorkRow = memo(function WorkRow({ entry }: { entry: WorkEntry }) {
  const { t } = useTranslation("chat");
  switch (entry.kind) {
    case "thinking": {
      const text = entry.text.trim();
      return (
        <Row
          entry={entry}
          icon="thinking"
          name={t("claude_chat_thinking")}
          preview={text.split("\n", 1)[0]}
          empty={!text}
        />
      );
    }
    case "peer":
      return <Row entry={entry} icon="mail" preview={singleLabel(t, entry)} />;
    case "task":
      return <TaskRow entry={entry} />;
    case "tool":
      return <ToolRow entry={entry} />;
  }
});

/** What `entry` opens to. */
export function WorkDetails({ id, entry, alone }: { id: string; entry: WorkEntry; alone?: boolean }) {
  switch (entry.kind) {
    case "thinking":
      return (
        <div id={id} className={styles.thinking} data-alone={alone || undefined}>
          <ClaudeProse content={entry.text.trim()} />
        </div>
      );
    case "peer":
      return <PeerCard id={id} entry={entry} />;
    case "tool":
      return <ToolCard id={id} entry={entry} alone={alone} />;
    case "task":
      return null;
  }
}

function Row({
  entry,
  icon,
  name,
  preview,
  empty,
  children,
}: {
  entry: WorkEntry;
  icon: IconName;
  name?: string | null;
  /** The start of what it opens to: with a name, not needed when it is open. */
  preview?: string | null;
  empty?: boolean;
  children?: ReactNode;
}) {
  const { hold } = useChatSurface();
  const [open, setOpen] = useOpened(entry.id);
  const bodyId = useId();
  return (
    <li className={styles.rowItem}>
      <button
        type="button"
        className={styles.row}
        aria-expanded={empty ? undefined : open}
        aria-controls={open ? bodyId : undefined}
        disabled={empty}
        onClick={(e) => {
          hold(e.currentTarget);
          setOpen(!open);
        }}
      >
        <Icon name={icon} size={14} className={styles.rowGlyph} />
        {name && <span className={styles.rowName}>{name}</span>}
        {preview !== undefined && (
          <span className={styles.rowPreview}>{(!open || !name) && preview}</span>
        )}
        {children}
        {!empty && <Icon name="chevron-right" size={14} className={styles.chevron} />}
      </button>
      {open && !empty && <WorkDetails id={bodyId} entry={entry} />}
    </li>
  );
}

const TASK_ICONS: Record<ClaudeTaskEntry["status"], IconName> = {
  completed: "check",
  failed: "warning",
  stopped: "stop",
};

function TaskRow({ entry }: { entry: ClaudeTaskEntry }) {
  const { t } = useTranslation("chat");
  return (
    <li className={styles.rowItem}>
      <div className={styles.row} data-static>
        <Icon name={TASK_ICONS[entry.status]} size={14} className={styles.rowGlyph} />
        <span className={styles.rowPreview} title={entry.title}>
          {singleLabel(t, entry)}
        </span>
      </div>
    </li>
  );
}

function ToolRow({ entry }: { entry: ClaudeToolEntry }) {
  const { t } = useTranslation("chat");
  const { worktreePath } = useChatSurface();
  const edit = useMemo(() => editOf(entry), [entry]);
  const kind = workKind(entry.name);
  const state = (
    <>
      {entry.status === "failed" && (
        <span className={styles.failed}>{t("claude_chat_tool_failed")}</span>
      )}
      {entry.duration_ms !== null && entry.duration_ms >= 1000 && (
        <span className={styles.time}>{formatDurationMs(entry.duration_ms)}</span>
      )}
    </>
  );
  if (kind === "sent") {
    const { to, text } = sentMessage(entry);
    const name = to ? t("claude_chat_to", { name: to }) : t("claude_chat_card_to_agent");
    return (
      <Row entry={entry} icon="send" name={name} preview={text.trim().split("\n", 1)[0]}>
        {state}
      </Row>
    );
  }
  const title = edit
    ? edit.files.map((f) => relativizePath(f.filePath, worktreePath)).join(", ")
    : relativizePath(titleOf(entry), worktreePath);
  const name =
    kind === "command" || edit ? null : (parseMcpToolName(entry.name)?.tool ?? entry.name);
  return (
    <Row entry={entry} icon={toolGlyphName(entry.name)} name={name}>
      <span className={styles.rowTitle} title={title}>
        {title || (kind === "command" && entry.name)}
      </span>
      {edit && <Churn edit={edit} />}
      {state}
    </Row>
  );
}
