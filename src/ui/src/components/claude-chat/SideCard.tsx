import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { answerClaudeQuestion } from "../../services/tauri/claudeChat";
import type { ClaudeSideQuestion } from "../../types/claudeChat";
import { LoadingLabel, Surface } from "../ui";
import { DockActions } from "./DockNote";
import styles from "./SideCard.module.css";

interface SideCardProps {
  sessionId: string;
  side: ClaudeSideQuestion;
  onOpenTerminal: () => void;
  /** It is closed: the keyboard goes back to the message box. */
  onDone: () => void;
}

/** What a person asked with `/btw`, and the answer. In the terminal it hides
 *  Claude's input box, so the machine may have closed it there already. */
export function SideCard({ sessionId, side, onOpenTerminal, onDone }: SideCardProps) {
  const { t } = useTranslation(["chat", "common"]);
  const titleId = useId();
  const [status, setStatus] = useState<"closing" | "failed" | null>(null);
  const close = async () => {
    if (status === "closing") return;
    setStatus("closing");
    try {
      // The card goes when the session says so.
      await answerClaudeQuestion(sessionId, side.id, "close");
      onDone();
    } catch (error) {
      console.error("[claude-chat] Failed to close the side question:", error);
      setStatus("failed");
    }
  };
  const rest = side.cut && (side.open ? t("side_question_rest_open") : t("side_question_rest"));
  return (
    <Surface className={styles.card} role="region" aria-labelledby={titleId}>
      <div id={titleId} className={styles.title}>
        <span className={styles.label}>{t("side_question")}</span> {side.question}
      </div>
      <div aria-live="polite">
        {side.answer && (
          <div className={styles.answer} tabIndex={0}>
            {side.answer}
          </div>
        )}
        {side.answering && <LoadingLabel label={t("side_question_answering")} />}
        {rest && <p className={styles.hint}>{rest}</p>}
      </div>
      {status === "failed" && (
        <p className={styles.hint} role="alert">
          {t("side_question_failed")}
        </p>
      )}
      <DockActions
        actions={[
          ...((side.cut && side.open) || status === "failed"
            ? [{ label: t("claude_ask_open_terminal"), onClick: onOpenTerminal }]
            : []),
          { label: t("common:close"), onClick: () => void close() },
        ]}
      />
    </Surface>
  );
}
