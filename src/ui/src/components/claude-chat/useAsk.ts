import { useCallback } from "react";
import type { AskProgress } from "../../stores/slices/claudeChatSlice";
import { useAppStore } from "../../stores/useAppStore";
import { answerClaudeAsk, giveClaudeAnswer } from "../../services/tauri/claudeChat";
import type { ClaudeAsk, ClaudeAskAnswer, ClaudeGivenAnswer } from "../../types/claudeChat";
import {
  allAnswers,
  answersAtOnce,
  answerText,
  NO_PICK,
  pickOf,
  togglePick,
  writeOwn,
  type Pick,
} from "./askAnswers";

const begin = (id: string | null): AskProgress => ({ id, status: "open", step: null, picks: {}, sent: {} });

export interface OpenAsk {
  ask: ClaudeAsk;
  status: AskProgress["status"];
  /** The question that shows, and what is picked for it. */
  step: number;
  pick: Pick;
  /** Who answered it already. */
  given: ClaudeGivenAnswer | null;
  /** The answer to it goes to Claude, with all others. */
  last: boolean;
  /** Rejects when it did not arrive, or came too late. */
  answer: (given: ClaudeAskAnswer) => Promise<void>;
  /** Pick a choice of the question that shows. */
  choose: (label: string) => void;
  back: () => void;
  /** Done with the question that shows. Rejects like `answer`. */
  goOn: () => Promise<void>;
  /** What the person wrote into the message box, as their own answer. */
  answerInWords: (text: string) => Promise<void>;
}

/** What Claude waits for, and how far the answer is. Several questions are
 *  answered together: whatever one person answered is over for everybody. */
export function useAsk(sessionId: string, ask: ClaudeAsk | null): OpenAsk | null {
  const askId = ask?.id ?? null;
  // Kept in the store: the person may look at another session in between.
  const known = useAppStore((s) => s.claudeAskProgress[sessionId]);
  const progress = known?.id === askId ? known : begin(askId);
  const setProgress = useCallback(
    (change: (now: AskProgress) => Partial<AskProgress>) => {
      const store = useAppStore.getState();
      const kept = store.claudeAskProgress[sessionId];
      const now = kept?.id === askId ? kept : begin(askId);
      store.setClaudeAskProgress(sessionId, { ...now, ...change(now) });
    },
    [sessionId, askId],
  );

  /** Whether it arrived is told by `status`, and by what this returns. */
  const send = useCallback(
    async (sending: () => Promise<void>, failed: Partial<AskProgress> = {}) => {
      try {
        // The card stays until the session says that the question is over.
        await sending();
      } catch (error) {
        const late = String(error).includes("ASK_OVER");
        if (!late) console.error("[claude-chat] Failed to answer:", error);
        setProgress(() => (late ? { status: "over" } : { ...failed, status: "failed" }));
        throw error;
      }
    },
    [setProgress],
  );
  const answer = useCallback(
    async (given: ClaudeAskAnswer) => {
      if (!askId) return;
      setProgress(() => ({ status: "sending" }));
      await send(() => answerClaudeAsk(sessionId, askId, given));
    },
    [sessionId, askId, send, setProgress],
  );

  if (!ask || !askId || progress.status === "over") return null;
  const { status, picks, sent } = progress;
  const { questions, given } = ask;
  const together = given !== undefined && questions.length > 1;
  const givenTo = (at: number) => given?.find((one) => one.question === at) ?? null;
  const missing = together ? questions.map((_, at) => at).filter((at) => !givenTo(at) && !(at in sent)) : [];
  const step = progress.step ?? missing[0] ?? (together ? questions.length - 1 : 0);
  const question = questions[step];
  const there = together ? givenTo(step) : null;
  const pick = picks[step] ?? (there ? pickOf(question, there.answer) : NO_PICK);
  const last = together ? missing.every((at) => at === step) && !there : step === questions.length - 1;

  const pickThis = (next: Pick) => setProgress((p) => ({ picks: { ...p.picks, [step]: next } }));
  const without = <T,>(all: Record<number, T>) => {
    const { [step]: _, ...others } = all;
    return others;
  };
  /** The question after this one: null when that is the one without an answer. */
  const after = !together || step + 1 < (missing.find((at) => at !== step) ?? 0) ? step + 1 : null;

  const giveThis = async (next: Pick) => {
    const words = answerText(next);
    if (words === null) return;
    if (words === there?.answer) return setProgress((p) => ({ step: after, picks: without(p.picks) }));
    setProgress((p) => ({
      status: last ? "sending" : "open",
      step: last ? step : after,
      picks: { ...p.picks, [step]: next },
      sent: last ? p.sent : { ...p.sent, [step]: words },
    }));
    const { sent: others } = useAppStore.getState().claudeAskProgress[sessionId];
    await send(() => giveClaudeAnswer(sessionId, askId, step, words, there !== null), {
      // Without an answer it is the one that shows, until somebody has one.
      step: there ? step : null,
      sent: without(others),
    });
    if (!last) setProgress((p) => ({ picks: without(p.picks) }));
  };
  /** On to the next question, or off to Claude after the last one. */
  const goOnWith = async (next: Pick) => {
    if (together) return giveThis(next);
    pickThis(next);
    const answers = allAnswers(questions, { ...picks, [step]: next });
    if (!last) setProgress(() => ({ step: step + 1 }));
    else if (answers) await answer({ type: "answers", answers });
  };

  return {
    ask,
    status,
    step,
    pick,
    given: there,
    last,
    answer,
    choose: (label) => {
      const next = togglePick(question, pick, label);
      if (question.multi_select) pickThis(next);
      else if (answersAtOnce(questions) || !last) goOnWith(next).catch(() => {});
      else pickThis(next);
    },
    // What was answered shows as it is now, not as this person once had it.
    back: () =>
      setProgress((p) => ({
        step: step - 1,
        picks: Object.fromEntries(Object.entries(p.picks).filter(([at]) => !together || Number(at) !== step - 1)),
      })),
    goOn: () => goOnWith(pick),
    answerInWords: async (text) => {
      if (ask.kind === "plan") return answer({ type: "deny", message: text });
      const next = writeOwn(question, pick, text);
      if (answerText(next) !== null) await goOnWith(next);
    },
  };
}
