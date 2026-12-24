import { useMemo, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { relativizePath } from "../../hooks/toolSummary";
import type { ClaudePeerEntry, ClaudeToolEntry } from "../../types/claudeChat";
import { formatChurn } from "../../utils/format";
import { languageForFile } from "../../utils/languageForFile";
import { parseToolInput } from "../../utils/toolInput";
import { summarizeToolActivityEdit } from "../chat/editActivitySummary";
import { parseMcpToolName } from "../chat/mcpToolName";
import { ClaudeProse } from "./ClaudeProse";
import { useChatSurface } from "./chatSurface";
import { Code } from "./Code";
import { DiffLines } from "./DiffLines";
import { SessionLink } from "./SessionLink";
import { readableInput, withoutLineNumbers } from "./toolInputText";
import { asActivity } from "./turns";
import { agentName, isHiddenSession, openedSession, sentMessage, titleOf, workKind } from "./workSummary";
import styles from "./Work.module.css";

export const editOf = (entry: ClaudeToolEntry) => summarizeToolActivityEdit(asActivity(entry));

export function Churn({ edit }: { edit: { added: number; removed: number } }) {
  if (edit.added === 0 && edit.removed === 0) return null;
  return (
    <span className={styles.churn}>
      <span data-type="added">{formatChurn(edit.added, "added")}</span>
      <span data-type="removed">{formatChurn(edit.removed, "removed")}</span>
    </span>
  );
}

function Card({ id, head, children }: { id: string; head: ReactNode; children: ReactNode }) {
  return (
    <div id={id} className={styles.card}>
      <div className={styles.cardHead}>{head}</div>
      {children}
    </div>
  );
}

function Prose({ text }: { text: string }) {
  return (
    <div className={styles.prose}>
      <ClaudeProse content={text} />
    </div>
  );
}

/** What another session or a subagent wrote to this one. */
export function PeerCard({ id, entry }: { id: string; entry: ClaudePeerEntry }) {
  const { t } = useTranslation("chat");
  const name = agentName(entry.from);
  const head = name ? (
    <>
      <span>{t("claude_chat_card_from")}</span>
      {entry.agent ? (
        <span className={styles.cardName}>{name}</span>
      ) : (
        <SessionLink name={name} id={entry.session_id} />
      )}
    </>
  ) : (
    t(isHiddenSession(entry) ? "claude_chat_from_another_session" : "claude_chat_card_from_agent")
  );
  return (
    <Card id={id} head={head}>
      <Prose text={entry.text} />
    </Card>
  );
}

/** What one tool got and gave. `alone`: no row above it names it. */
export function ToolCard({ id, entry, alone }: { id: string; entry: ClaudeToolEntry; alone?: boolean }) {
  switch (workKind(entry.name)) {
    case "sent":
      return <SentCard id={id} entry={entry} />;
    case "open":
      return <OpenedCard id={id} entry={entry} />;
    default:
      return <AnyToolCard id={id} entry={entry} alone={alone} />;
  }
}

function SentCard({ id, entry }: { id: string; entry: ClaudeToolEntry }) {
  const { t } = useTranslation("chat");
  const { to, text } = sentMessage(entry);
  const head = to ? (
    <>
      <span>{t("claude_chat_card_to")}</span>
      <SessionLink name={to} />
    </>
  ) : (
    t("claude_chat_card_to_agent")
  );
  return (
    <Card id={id} head={head}>
      {/* Without a text: shortened, or in another form than we know. */}
      {text ? <Prose text={text} /> : <Code text={readableInput(entry.input, entry.name)} />}
      {/* Claude Code says here when a message is held back or got lost. */}
      <Result entry={entry} />
    </Card>
  );
}

function OpenedCard({ id, entry }: { id: string; entry: ClaudeToolEntry }) {
  const { t } = useTranslation("chat");
  const name = openedSession(entry);
  const task = parseToolInput(entry.input)?.task;
  return (
    <Card
      id={id}
      head={
        <>
          <span>{t("claude_chat_card_session")}</span>
          {name && <SessionLink name={name} />}
        </>
      }
    >
      {typeof task === "string" ? (
        <Prose text={task} />
      ) : (
        <Code text={readableInput(entry.input, entry.name)} />
      )}
      {entry.status === "failed" && <Result entry={entry} />}
    </Card>
  );
}

/** The path says it all, and stands above. */
function isOnlyPath(entry: ClaudeToolEntry): boolean {
  const input = parseToolInput(entry.input);
  return !!input && Object.keys(input).every((key) => key === "file_path");
}

function AnyToolCard({ id, entry, alone }: { id: string; entry: ClaudeToolEntry; alone?: boolean }) {
  const { worktreePath } = useChatSurface();
  const edit = useMemo(() => editOf(entry), [entry]);
  const isCommand = workKind(entry.name) === "command";
  const isRead = entry.name === "Read";
  const input = edit || (isRead && isOnlyPath(entry)) ? "" : readableInput(entry.input, entry.name);
  const path = isRead ? parseToolInput(entry.input)?.file_path : null;
  const title = edit
    ? edit.files.map((f) => relativizePath(f.filePath, worktreePath)).join(", ")
    : isCommand
      ? ""
      : relativizePath(titleOf(entry), worktreePath);
  return (
    <Card
      id={id}
      head={
        <>
          <span className={styles.cardName}>{parseMcpToolName(entry.name)?.tool ?? entry.name}</span>
          {alone && title && (
            <span className={styles.cardTitle} title={title}>
              {title}
            </span>
          )}
          {alone && edit && <Churn edit={edit} />}
        </>
      }
    >
      {edit?.files.map((file) => <DiffLines key={file.filePath} file={file} />)}
      {input && <Code text={input} language={isCommand ? "bash" : null} prompt={isCommand} />}
      {/* "The file was updated" says nothing the change doesn't. */}
      {(!edit || entry.status === "failed") && (
        <Result entry={entry} language={typeof path === "string" ? languageForFile(path) : null} />
      )}
    </Card>
  );
}

function Result({ entry, language = null }: { entry: ClaudeToolEntry; language?: string | null }) {
  const { t } = useTranslation("chat");
  const text = entry.result?.trimEnd() ?? "";
  const failed = entry.status === "failed";
  return (
    <>
      {text && (
        <Code
          text={language && !failed ? withoutLineNumbers(text) : text}
          language={failed ? null : language}
          failed={failed}
        />
      )}
      {!text && entry.status !== "running" && (
        <p className={styles.note}>{t("claude_chat_no_result")}</p>
      )}
      {entry.cut && <p className={styles.note}>{t("claude_chat_cut")}</p>}
    </>
  );
}
