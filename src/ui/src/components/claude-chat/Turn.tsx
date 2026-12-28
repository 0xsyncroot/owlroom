import { memo, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useCopyToClipboard } from "../../hooks/useCopyToClipboard";
import type { ClaudeNoteEntry, ClaudePromptEntry } from "../../types/claudeChat";
import { formatDurationMs } from "../chat/chatHelpers";
import { agentNamed } from "../claude-session/sessionAgent";
import { useSettled } from "../claude-session/useSettled";
import { formatTime } from "../scheduler/calendarFormat";
import { Icon } from "../ui";
import { ClaudeProse } from "./ClaudeProse";
import { useChatSurface, useHolderName } from "./chatSurface";
import { DeliveryNote, IdleNote } from "./DeliveryNote";
import { MessageFiles, NamedFiles, SentFiles } from "./files/MessageFiles";
import { PersonText } from "./files/PictureNames";
import { MessageMore } from "./MessageMenu";
import type { OnItsWay } from "./pendingPrompts";
import { TaskCard } from "./TaskCard";
import type { Turn as TurnData, TurnBlock } from "./turns";
import { useLiveText } from "./useLiveText";
import { useOpened } from "./useOpened";
import { Work } from "./Work";
import styles from "./Turn.module.css";

/** What a person sent and what Claude did and said about it. */
export const Turn = memo(function Turn({
  turn,
  live,
  writing = false,
  tasksBelow = null,
  by = "claude",
}: {
  turn: TurnData;
  live: boolean;
  /** Claude's next words are coming in below. */
  writing?: boolean;
  /** The list of tasks that stands at the end of the conversation now. */
  tasksBelow?: string | null;
  /** Who did it. */
  by?: string | null;
}) {
  const { t } = useTranslation("chat");
  const said = turn.blocks.flatMap((b) => (b.type === "text" ? [b.entry.text] : []));
  return (
    <article className={styles.turn} data-turn={turn.id} data-live={live || undefined}>
      {turn.prompt && <Bubble prompt={turn.prompt} />}
      {turn.blocks.map((block, i) =>
        // Both are at the end of the conversation then, see Now.
        block.id === tasksBelow ||
        (live && block.type === "work" && !writing && i === turn.blocks.length - 1) ? null : (
          <Block key={block.id} block={block} live={live} by={by} />
        ),
      )}
      {!live && said.length > 0 && (
        <footer className={styles.foot}>
          <CopyText text={said.join("\n\n")} label={t("message_copy")} />
          <MessageMore className={styles.copy} />
          {turn.durationMs !== null && (
            <span className={styles.duration}>{formatDurationMs(turn.durationMs)}</span>
          )}
        </footer>
      )}
    </article>
  );
});

const Block = memo(function Block({ block, live, by }: { block: TurnBlock; live: boolean; by: string | null }) {
  switch (block.type) {
    case "text":
      return <ClaudeText text={block.entry.text} />;
    case "work": {
      // What still runs has its own line at the end.
      const done = live
        ? block.entries.filter((e) => e.kind !== "tool" || e.status !== "running")
        : block.entries;
      return done.length > 0 ? <Work entries={done} /> : null;
    }
    case "tasks":
      return <TaskCard id={block.id} tasks={block.tasks} live={live} />;
    case "answers":
      return (
        <dl className={styles.answers}>
          {block.answers.map(({ question, answer }) => (
            <div key={question}>
              <dt>{question}</dt>
              <dd>{answer}</dd>
            </div>
          ))}
        </dl>
      );
    case "note":
      return <Note entry={block.entry} by={by} />;
    case "delivery":
      return <DeliveryNote entry={block.entry} />;
    case "idle":
      return <IdleNote entry={block.entry} />;
  }
});

export function ClaudeText({ text, growing }: { text: string; growing?: boolean }) {
  return (
    <div className={styles.text} data-said>
      <ClaudeProse content={text} collapsibleCodeBlocks growing={growing} />
    </div>
  );
}

/** The text Claude is writing right now. Nothing around it is drawn with it. */
export function LiveText({ sessionId }: { sessionId: string }) {
  return <ClaudeText text={useLiveText(sessionId)} growing />;
}

/** Claude Code's words when nothing more fits into the conversation. */
const FULL = "Prompt is too long";

function Note({ entry, by }: { entry: ClaudeNoteEntry; by: string | null }) {
  const { t } = useTranslation("chat");
  if (entry.note === "error") {
    return (
      <div className={styles.error} role="alert">
        <Icon name="warning" size={14} />
        <span>
          <strong>{by ? t("claude_chat_error", { agent: agentNamed(by) }) : t("agent_error")}</strong>
          {entry.text && <span className={styles.errorText}>{entry.text}</span>}
          {by === "claude" && entry.text.startsWith(FULL) && (
            <span className={styles.errorText}>{t("claude_chat_full")}</span>
          )}
        </span>
      </div>
    );
  }
  if (entry.note === "command") return <pre className={styles.command}>{entry.text}</pre>;
  if (entry.note === "agent") {
    return <p className={styles.note}>{t("agent_continues", { agent: agentNamed(entry.text) })}</p>;
  }
  const label =
    entry.note === "compacted" ? t("claude_chat_compacted") : t("claude_chat_interrupted");
  return <p className={styles.note}>{label}</p>;
}

const LONG_LINES = 12;
const LINE_LENGTH = 68;

/** Longer than what a bubble shows at first. By counting: measuring every
 *  bubble of a long conversation costs too much. */
function isLong(text: string): boolean {
  let lines = 0;
  for (const line of text.split("\n")) {
    lines += Math.max(1, Math.ceil(line.length / LINE_LENGTH));
    if (lines > LONG_LINES + 2) return true;
  }
  return false;
}

/** Who sent a message from another machine is known a moment after the
 *  message. Until then a person's own must not carry the host's name. */
const SENDER_KNOWN_MS = 5000;

function useSenderName(prompt: ClaudePromptEntry): string | null {
  const { nameOf } = useChatSurface();
  const [isNew] = useState(() => Date.now() - prompt.at_ms < SENDER_KNOWN_MS);
  const unsure = isNew && !prompt.sender && !prompt.unknown_sender;
  const waited = useSettled(unsure, SENDER_KNOWN_MS);
  return unsure && !waited ? null : nameOf(prompt);
}

function Bubble({ prompt }: { prompt: ClaudePromptEntry }) {
  const { t, i18n } = useTranslation("chat");
  const name = useSenderName(prompt);
  const time = (
    <time dateTime={new Date(prompt.at_ms).toISOString()}>
      {formatTime(prompt.at_ms, i18n.language)}
    </time>
  );
  return (
    <div
      className={styles.prompt}
      data-prompt
      data-files={prompt.files?.length ? true : undefined}
    >
      {name !== null && (
        <div className={styles.sender}>
          <span className={styles.senderName} title={name}>
            {name}
          </span>
          {time}
        </div>
      )}
      <MessageFiles prompt={prompt} />
      <BubbleText id={prompt.id} text={prompt.text} images={prompt.files ? 0 : prompt.images} />
      <div className={styles.promptFoot}>
        {name === null && time}
        {prompt.text && <CopyText text={prompt.text} label={t("message_copy")} />}
        <MessageMore className={styles.copy} />
      </div>
    </div>
  );
}

function BubbleText({ id, text, images }: { id: string; text: string; images: number }) {
  const { t } = useTranslation("chat");
  const { hold } = useChatSurface();
  const [open, setOpen] = useOpened(id);
  const long = isLong(text);
  if (!text && images === 0) return null;
  return (
    <div className={styles.bubble}>
      {images > 0 && (
        <span className={styles.images}>
          <Icon name="file-image" size={14} />
          {t("claude_chat_images", { count: images })}
        </span>
      )}
      {text && (
        <p className={styles.bubbleText} data-clamped={(long && !open) || undefined}>
          <PersonText text={text} />
        </p>
      )}
      {long && (
        <button
          type="button"
          className={styles.more}
          aria-expanded={open}
          onClick={(e) => {
            const bubble = e.currentTarget.parentElement;
            if (bubble) hold(bubble);
            setOpen(!open);
          }}
        >
          {open ? t("agent_result_show_less") : t("claude_sent_show_more")}
        </button>
      )}
    </div>
  );
}

/** What another Claude session wrote to this one. */
function Peer({ from, text }: { from: string; text: string }) {
  const { t } = useTranslation("chat");
  return (
    <section className={styles.peer}>
      <div className={styles.peerFrom}>{from.trim() ? t("claude_chat_from", { name: from }) : t("claude_chat_from_another_session")}</div>
      <ClaudeProse content={text} />
    </section>
  );
}

/** One that didn't help may be pressed again. */
const PRESSED_MS = 4000;

/** Stops the turn: Claude then takes what waits by itself. */
function SendNow({ onSendNow }: { onSendNow: () => void }) {
  const { t } = useTranslation("chat");
  const agent = useHolderName();
  // A second one would stop the turn that begins with the message.
  const [pressed, setPressed] = useState(false);
  useEffect(() => {
    if (!pressed) return;
    const timer = setTimeout(() => setPressed(false), PRESSED_MS);
    return () => clearTimeout(timer);
  }, [pressed]);
  return (
    <button
      type="button"
      className={styles.sendNow}
      disabled={pressed}
      title={t("claude_chat_send_now_title", { agent })}
      onClick={() => {
        setPressed(true);
        onSendNow();
      }}
    >
      {t("claude_chat_send_now")}
    </button>
  );
}

/** Take it back while Claude has not read it. `edit`: into the message box. */
function TakeBack({
  onTakeBack,
  mayEdit,
}: {
  onTakeBack: (edit: boolean) => Promise<unknown>;
  mayEdit: boolean;
}) {
  const { t } = useTranslation("chat");
  const agent = useHolderName();
  const [busy, setBusy] = useState(false);
  const take = (edit: boolean) => {
    setBusy(true);
    void onTakeBack(edit).finally(() => setBusy(false));
  };
  return (
    <>
      {mayEdit && (
        <button
          type="button"
          className={styles.sendNow}
          disabled={busy}
          title={t("claude_chat_edit_waiting_title")}
          onClick={() => take(true)}
        >
          {t("claude_chat_edit_waiting")}
        </button>
      )}
      <button
        type="button"
        className={styles.sendNow}
        disabled={busy}
        title={t("claude_chat_cancel_waiting_title", { agent })}
        onClick={() => take(false)}
      >
        {t("claude_chat_cancel_waiting")}
      </button>
    </>
  );
}

const HELD = {
  turn: "claude_chat_queued",
  question: "claude_held_question",
  typing: "claude_held_typing",
  starting: "claude_held_starting",
  busy: "claude_held_busy",
  side: "claude_held_side",
} as const;

/** A message on its way: Claude has not taken it up yet. */
export function WaitingMessage({
  message: { from, agent, text, files, images = 0, names, by, own, held = "turn", sender = null },
  together = false,
  onSendNow = null,
  onTakeBack = null,
  mayEdit = true,
  onOpenTerminal,
}: {
  message: OnItsWay;
  /** Others write here too, so this person's own say so. */
  together?: boolean;
  onSendNow?: (() => void) | null;
  /** Null when this person can't take it back. */
  onTakeBack?: ((edit: boolean) => Promise<unknown>) | null;
  mayEdit?: boolean;
  onOpenTerminal?: () => void;
}) {
  const { t } = useTranslation("chat");
  const { nameOf } = useChatSurface();
  const holder = useHolderName();
  if (from !== null) {
    return (
      <div className={styles.fromPeer}>
        {agent ? (
          // As it will stand in the conversation.
          <Work entries={[{ id: `waiting:${text}`, at_ms: 0, kind: "peer", from, text, agent }]} />
        ) : (
          <Peer from={from} text={text} />
        )}
        <div className={styles.queued}>{t("claude_chat_queued", { agent: holder })}</div>
      </div>
    );
  }
  const others = by === undefined || own ? null : nameOf({ sender });
  const isOwn = own || (by !== undefined && others === null);
  const name = isOwn && together ? t("you_label") : others;
  return (
    <div
      className={styles.prompt}
      data-pending
      data-files={files?.length || names?.length ? true : undefined}
    >
      {name !== null && (
        <div className={styles.sender}>
          <span className={styles.senderName} title={name}>
            {name}
          </span>
        </div>
      )}
      {files && <SentFiles files={files} />}
      {!files && names && <NamedFiles names={names} />}
      <BubbleText id={`waiting:${text}`} text={text} images={files ? 0 : images} />
      <div className={styles.waits}>
        {onSendNow ? (
          <SendNow onSendNow={onSendNow} />
        ) : (
          <span className={styles.queued}>{t(HELD[held] ?? HELD.turn, { agent: holder })}</span>
        )}
        {(held === "typing" || held === "busy") && onOpenTerminal && (
          <button type="button" className={styles.sendNow} onClick={onOpenTerminal}>
            {t("claude_ask_open_terminal")}
          </button>
        )}
        {onTakeBack && <TakeBack onTakeBack={onTakeBack} mayEdit={mayEdit} />}
      </div>
    </div>
  );
}

function CopyText({ text, label }: { text: string; label: string }) {
  const { t } = useTranslation("chat");
  const { copied, copy } = useCopyToClipboard();
  const shown = copied ? t("message_copied") : label;
  return (
    <button
      type="button"
      className={styles.copy}
      aria-label={shown}
      title={shown}
      onClick={() => void copy(text)}
    >
      <Icon name={copied ? "check" : "copy"} size={14} />
    </button>
  );
}
