import { useCallback, useMemo, type ReactNode } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { usePacedStore } from "../../hooks/usePacedStore";
import type { AppState } from "../../stores/useAppStore";
import { claudeStatusLabel } from "../claude-session/claudeStatus";
import { anyPersonLabel } from "../claude-session/people";
import { agentName } from "../claude-session/sessionAgent";
import { cx } from "../ui/cx";
import {
  sessionSignal,
  strongestSignal,
  type SessionSign,
  type SessionSignal,
} from "./sessionRowState";
import styles from "./SessionDot.module.css";

const CLASS: Record<SessionSign, string> = {
  failed: styles.failed,
  "needs-you": styles.needsYou,
  tagged: styles.tagged,
  running: styles.running,
  done: styles.done,
};

/** The dot alone, for a place that knows the state. `label` says it in words;
 *  leave it out where the words stand beside the dot. `word` writes a short
 *  one there. */
export function SignDot({
  sign,
  label,
  word,
  className,
}: {
  sign: SessionSign;
  label?: string;
  word?: string;
  className?: string;
}) {
  return (
    <span
      className={cx(styles.sign, CLASS[sign], className)}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      title={label}
      data-sign={sign}
    >
      <span className={styles.dot} />
      {word && <span className={styles.word}>{word}</span>}
    </span>
  );
}

/** "Needs you: Wants to run: npm test", and the short word for it. */
function signalTexts(
  t: TFunction<["chat", "sidebar", "panel"]>,
  tChat: TFunction<"chat">,
  signal: SessionSignal,
): { word: string; label: string } {
  const say = (word: string, detail?: string | null) => ({
    word,
    label: detail ? t("chat:session_sign_detail", { state: word, detail }) : word,
  });
  switch (signal.sign) {
    case "failed":
      return say(
        t("chat:rich_status_failed"),
        signal.reason ?? (signal.code ? t("chat:claude_ended_code", { code: signal.code, agent: agentName(signal.agent ?? "claude") }) : null),
      );
    case "needs-you": {
      const { reason, detail } = signal.ask;
      const question = reason === "question" && detail;
      return say(
        t("chat:rich_status_needs_you"),
        question || claudeStatusLabel(tChat, { state: "idle", waiting: { ...signal.ask, since_ms: 0 } }),
      );
    }
    case "tagged":
      return say(
        signal.people.length > 0
          ? t("panel:waiting_for", {
              people: signal.people.map((person) => anyPersonLabel(tChat, person)).join(", "),
            })
          : t("panel:tagged_here"),
      );
    case "running":
      return say(signal.compacting ? t("sidebar:status_compacting") : t("chat:rich_status_running"));
    case "done":
      return say(t("chat:rich_status_done"));
  }
}

/** The dot of what `select` finds in the store, or nothing. */
export function SignalDot({
  select,
  word = false,
  className,
  otherwise = null,
}: {
  /** Keep it stable: a new one runs again on every render. */
  select: (state: AppState) => SessionSignal | null;
  word?: boolean;
  className?: string;
  /** Stands there while there is no dot. */
  otherwise?: ReactNode;
}) {
  const { t } = useTranslation(["chat", "sidebar", "panel"]);
  const { t: tChat } = useTranslation("chat");
  // As text, so that a row draws again only when it says something else.
  const key = usePacedStore((s) => {
    const signal = select(s);
    return signal ? JSON.stringify(signal) : "";
  });
  const signal = useMemo(() => (key ? (JSON.parse(key) as SessionSignal) : null), [key]);
  if (!signal) return otherwise;
  const texts = signalTexts(t, tChat, signal);
  return (
    <SignDot
      sign={signal.sign}
      label={texts.label}
      word={word ? texts.word : undefined}
      className={className}
    />
  );
}

function sessionById(s: AppState, id: string) {
  const workspaceId = s.claudeSessions[id]?.workspace_id;
  const lists = workspaceId ? [s.sessionsByWorkspace[workspaceId]] : Object.values(s.sessionsByWorkspace);
  for (const list of lists) {
    const found = list?.find((session) => session.id === id);
    if (found) return found;
  }
  return undefined;
}

/**
 * The state of a session, or the most urgent one of several: one dot, whose
 * tooltip and spoken name say it in words. Nothing when there is no news.
 */
export function SessionDot({
  sessionIds,
  word,
  className,
}: {
  /** With commas between them. */
  sessionIds: string;
  /** Write "Running", "Needs you"… beside the dot. */
  word?: boolean;
  className?: string;
}) {
  const select = useCallback(
    (s: AppState) =>
      strongestSignal(
        (sessionIds ? sessionIds.split(",") : []).map((id) => sessionSignal(s, id, sessionById(s, id))),
      ),
    [sessionIds],
  );
  return <SignalDot select={select} word={word} className={className} />;
}
