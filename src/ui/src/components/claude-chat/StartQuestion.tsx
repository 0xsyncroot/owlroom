import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { answerClaudeQuestion } from "../../services/tauri/claudeChat";
import { openUrl } from "../../services/tauri/shell";
import type { ClaudeStartQuestion } from "../../types/claudeChat";
import { mayTakeFocus } from "../claude-session/terminalFocus";
import { Button, Surface } from "../ui";
import styles from "./StartQuestion.module.css";
import { trustOptions } from "./trustOptions";
import { useFreshGuard } from "./useFreshGuard";
import { useReadToEnd } from "./useReadToEnd";

const GUIDE = "https://code.claude.com/docs/en/permissions";

interface StartQuestionProps {
  sessionId: string;
  question: ClaudeStartQuestion;
  /** Where the folder is. */
  machine: string;
  /** Who has to decide, when that isn't the person here. */
  waitsFor: string | null;
  onScreen: boolean;
  /** The person did not trust the folder. */
  onRefused: () => void;
  /** Put it away; the question stays open. */
  onClose: () => void;
  /** It can't be answered from here. */
  onTerminal: () => void;
}

/**
 * What Claude Code asks before its input box is there, in place of its
 * terminal. It lies over its session only, so that the others stay in reach.
 * Nothing in it is answered by itself. Mount it with the question's id as key.
 */
export function StartQuestion({
  sessionId,
  question,
  machine,
  waitsFor,
  onScreen,
  onRefused,
  onClose,
  onTerminal,
}: StartQuestionProps) {
  const { t } = useTranslation(["chat", "common"]);
  const titleId = useId();
  const textId = useId();
  const [status, setStatus] = useState<"open" | "sending" | "failed">("open");
  const { restart, isFresh } = useFreshGuard();
  const cardRef = useRef<HTMLElement>(null);
  const safeRef = useRef<HTMLButtonElement>(null);
  const { boxRef, read, check } = useReadToEnd<HTMLDivElement>(question.id);

  useEffect(() => {
    if (!onScreen) return;
    restart();
    if (mayTakeFocus()) (safeRef.current ?? cardRef.current)?.focus({ preventScroll: true });
  }, [onScreen, restart]);

  const trust = trustOptions(question);
  const answer = async (option: string, after?: () => void) => {
    setStatus("sending");
    try {
      // It stays until the session says that the question is over.
      await answerClaudeQuestion(sessionId, question.id, option);
      after?.();
    } catch (error) {
      if (String(error).includes("QUESTION_CHANGED")) return onTerminal();
      console.error("[claude-chat] Failed to answer:", error);
      setStatus("failed");
    }
  };

  const busy = status === "sending";
  const keyDown = (e: KeyboardEvent<HTMLElement>) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    onClose();
  };

  return (
    <div className={styles.over}>
      <Surface
        ref={cardRef}
        level={3}
        shadow="lg"
        role="dialog"
        tabIndex={-1}
        aria-labelledby={titleId}
        aria-describedby={textId}
        className={styles.card}
        onKeyDownCapture={(e: KeyboardEvent<HTMLElement>) => {
          if ((!isFresh() && !e.repeat) || (e.key !== "Enter" && e.key !== " ")) return;
          e.preventDefault();
          e.stopPropagation();
        }}
        onClickCapture={(e) => {
          if (isFresh()) e.stopPropagation();
        }}
        onKeyDown={keyDown}
      >
        <h3 id={titleId} className={styles.title}>
          {trust ? t("start_trust_title") : question.title}
        </h3>
        <div ref={boxRef} className={styles.text} onScroll={check} tabIndex={read ? undefined : 0}>
          <div id={textId}>
            {trust && <p>{t("start_trust_text")}</p>}
            {/* Also under our own sentence: what Claude warns of has to be seen. */}
            {question.lines.map((line, i) => (
              <p key={i}>{line}</p>
            ))}
          </div>
          {question.path && (
            <div className={styles.place}>
              <span className={styles.path}>{question.path}</span>
              <span className={styles.machine}>{t("start_on_machine", { machine })}</span>
            </div>
          )}
          {trust && (
            <button type="button" className={styles.guide} onClick={() => void openUrl(GUIDE).catch(() => {})}>
              {t("start_guide")}
            </button>
          )}
        </div>
        {!read && !waitsFor && <p className={styles.hint}>{t("start_read_on")}</p>}
        {status === "failed" && (
          <p className={styles.failed} role="alert">
            {t("claude_ask_failed")}
          </p>
        )}
        {waitsFor ? (
          <p className={styles.hint} role="status">
            {t("start_waits_for", { name: waitsFor })}
          </p>
        ) : (
          <div className={styles.actions} aria-busy={busy || undefined}>
            {trust ? (
              <>
                <Button ref={safeRef} disabled={busy} onClick={() => void answer(trust.no, onRefused)}>
                  {t("common:cancel")}
                </Button>
                <Button variant="primary" disabled={busy || !read} onClick={() => void answer(trust.yes)}>
                  {t("start_trust_yes")}
                </Button>
              </>
            ) : (
              question.options.map((option) => (
                <Button key={option} disabled={busy || !read} onClick={() => void answer(option)}>
                  {option}
                </Button>
              ))
            )}
          </div>
        )}
      </Surface>
    </div>
  );
}
