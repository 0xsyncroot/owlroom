import { useCallback } from "react";
import type { AskProgress } from "../../stores/slices/claudeChatSlice";
import { useAppStore } from "../../stores/useAppStore";
import { answerClaudeAsk } from "../../services/tauri/claudeChat";
import type { ClaudeAsk, ClaudeAskAnswer } from "../../types/claudeChat";
import { allAnswers, answersAtOnce, answerText, NO_PICK, togglePick, writeOwn, type Pick } from "./askAnswers";

const begin = (id: string | null): AskProgress => ({ id, status: "open", step: 0, picks: {} });

export interface OpenAsk extends Omit<AskProgress, "id"> {
  ask: ClaudeAsk;
  /** Rejects when it did not arrive, or came too late. */
  answer: (given: ClaudeAskAnswer) => Promise<void>;
  /** Pick a choice of the question that shows. */
  choose: (label: string) => void;
  goTo: (step: number) => void;
  /** What the person wrote into the message box, as their own answer. */
  answerInWords: (text: string) => Promise<void>;
}

/** What Claude waits for, and how far the person's answer is. */
export function useAsk(sessionId: string, ask: ClaudeAsk | null): OpenAsk | null {
  const askId = ask?.id ?? null;
  // Kept in the store: the person may look at another session in between.
  const known = useAppStore((s) => s.claudeAskProgress[sessionId]);
  const progress = known?.id === askId ? known : begin(askId);
  const setProgress = useCallback(
    (change: (now: AskProgress) => AskProgress) => {
      const store = useAppStore.getState();
      const now = store.claudeAskProgress[sessionId];
      store.setClaudeAskProgress(sessionId, change(now?.id === askId ? now : begin(askId)));
    },
    [sessionId, askId],
  );

  const answer = useCallback(
    async (given: ClaudeAskAnswer) => {
      if (!askId) return;
      const now = (status: AskProgress["status"]) =>
        setProgress((p) => ({ ...p, status }));
      now("sending");
      try {
        // The card stays until the session says that the question is over.
        await answerClaudeAsk(sessionId, askId, given);
      } catch (error) {
        const late = String(error).includes("ASK_OVER");
        if (!late) console.error("[claude-chat] Failed to answer:", error);
        now(late ? "over" : "failed");
        throw error;
      }
    },
    [sessionId, askId, setProgress],
  );

  if (!ask || progress.status === "over") return null;
  const { status, step, picks } = progress;
  const { questions } = ask;
  const question = questions[step];
  const pick = picks[step] ?? NO_PICK;

  const pickThis = (next: Pick) => setProgress((p) => ({ ...p, picks: { ...p.picks, [step]: next } }));
  const goTo = (next: number) => setProgress((p) => ({ ...p, step: next }));
  /** On to the next question, or off to Claude after the last one. */
  const goOn = async (next: Pick) => {
    pickThis(next);
    const answers = allAnswers(questions, { ...picks, [step]: next });
    if (step < questions.length - 1) goTo(step + 1);
    else if (answers) await answer({ type: "answers", answers });
  };

  return {
    ask,
    status,
    step,
    picks,
    answer,
    goTo,
    choose: (label) => {
      const next = togglePick(question, pick, label);
      if (question.multi_select) pickThis(next);
      else if (answersAtOnce(questions) || step < questions.length - 1) goOn(next).catch(() => {});
      else pickThis(next);
    },
    answerInWords: async (text) => {
      if (ask.kind === "plan") return answer({ type: "deny", message: text });
      const next = writeOwn(question, pick, text);
      if (answerText(next) !== null) await goOn(next);
    },
  };
}
