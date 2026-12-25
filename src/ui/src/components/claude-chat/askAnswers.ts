import type { ClaudeAskQuestion } from "../../types/claudeChat";

/** What a person has picked for one question so far. */
export interface Pick {
  labels: string[];
  /** "Something else": the person's own words, when that is chosen. */
  own: string | null;
}

export const NO_PICK: Pick = { labels: [], own: null };

export function togglePick(question: ClaudeAskQuestion, pick: Pick, label: string): Pick {
  if (!question.multi_select) return { labels: [label], own: null };
  return pick.labels.includes(label)
    ? { ...pick, labels: pick.labels.filter((l) => l !== label) }
    : // In the order of the question, not of the clicks.
      {
        ...pick,
        labels: question.options.map((o) => o.label).filter((l) => l === label || pick.labels.includes(l)),
      };
}

export function writeOwn(question: ClaudeAskQuestion, pick: Pick, own: string | null): Pick {
  return { labels: question.multi_select ? pick.labels : [], own };
}

/** The answer as Claude takes it, or null while there is none. */
export function answerText(pick: Pick): string | null {
  const own = pick.own?.trim();
  const parts = own ? [...pick.labels, own] : pick.labels;
  return parts.length > 0 ? parts.join(", ") : null;
}

/** What was picked to get this `answer`: `answerText` the other way round. */
export function pickOf(question: ClaudeAskQuestion, answer: string): Pick {
  const labels: string[] = [];
  let rest = answer;
  for (const { label } of question.options) {
    if (rest !== label && !rest.startsWith(`${label}, `)) continue;
    labels.push(label);
    rest = rest.slice(label.length + 2);
    if (!question.multi_select) break;
  }
  return { labels, own: rest || null };
}

/** Every answer by its question, or null while one is missing. */
export function allAnswers(
  questions: ClaudeAskQuestion[],
  picks: Record<number, Pick>,
): Record<string, string> | null {
  const answers: Record<string, string> = {};
  for (const [i, { question }] of questions.entries()) {
    const answer = answerText(picks[i] ?? NO_PICK);
    if (answer === null) return null;
    answers[question] = answer;
  }
  return answers;
}

/** One question with one choice needs no extra "Send". */
export function answersAtOnce(questions: ClaudeAskQuestion[]): boolean {
  return questions.length === 1 && !questions[0].multi_select;
}
