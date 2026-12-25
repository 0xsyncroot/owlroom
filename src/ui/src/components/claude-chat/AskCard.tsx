import { useId, useLayoutEffect, useMemo, useRef, type KeyboardEvent, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { mayTakeFocus } from "../claude-session/terminalFocus";
import { useSettled } from "../claude-session/useSettled";
import { Button, Icon, LoadingLabel, Surface } from "../ui";
import { answersAtOnce, answerText } from "./askAnswers";
import { ClaudeProse } from "./ClaudeProse";
import { DiffLines } from "./DiffLines";
import { permissionContent, planExtras } from "./toolInputText";
import type { OpenAsk } from "./useAsk";
import { useFreshGuard } from "./useFreshGuard";
import { useReadToEnd } from "./useReadToEnd";
import { workKind } from "./workSummary";
import styles from "./AskCard.module.css";

const SENDING_DELAY_MS = 300;

interface AskCardProps {
  open: OpenAsk;
  /** It is what the person looks at, so it may take the keyboard. */
  onScreen: boolean;
}

/** What Claude waits for, to be answered with one click. An answer in own
 *  words is written into the message box below. */
export function AskCard({ open, onScreen }: AskCardProps) {
  const { t } = useTranslation("chat");
  const { ask, status, step } = open;
  const cardRef = useRef<HTMLElement>(null);
  const slow = useSettled(status === "sending", SENDING_DELAY_MS);
  const titleId = useId();
  const { restart, isFresh } = useFreshGuard();

  // Each question takes the keyboard, unless the person is writing. The card
  // gets it, never an answer: Enter must not say yes to something unread.
  useLayoutEffect(() => {
    if (!onScreen) return;
    restart();
    const focused = document.activeElement;
    const writing =
      (focused instanceof HTMLTextAreaElement || focused instanceof HTMLInputElement) &&
      focused.value !== "";
    if (!writing && mayTakeFocus()) cardRef.current?.focus({ preventScroll: true });
  }, [onScreen, ask.id, step, restart]);

  /** The arrows go through the choices, a digit picks one. */
  const handleKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const choices = [...e.currentTarget.querySelectorAll<HTMLButtonElement>("[data-choice]")];
    const steps: Record<string, number> = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 };
    if (e.key in steps) {
      const at = choices.indexOf(document.activeElement as HTMLButtonElement);
      // The arrows scroll a plan that has the focus.
      if (at < 0 && e.target !== e.currentTarget) return;
      e.preventDefault();
      const next = at < 0 && steps[e.key] < 0 ? choices.length - 1 : at + steps[e.key];
      choices[(next + choices.length) % choices.length]?.focus();
    } else if (ask.kind === "question" && /^[1-9]$/.test(e.key)) {
      const choice = choices[Number(e.key) - 1];
      if (!choice) return;
      e.preventDefault();
      choice.focus();
      choice.click();
    }
  };

  return (
    <Surface
      ref={cardRef}
      as="section"
      role="group"
      tabIndex={-1}
      aria-labelledby={titleId}
      className={styles.card}
      onKeyDownCapture={(e: KeyboardEvent<HTMLElement>) => {
        if (!isFresh() && !(e.repeat && e.key === "Enter")) return;
        e.preventDefault();
        e.stopPropagation();
      }}
      onClickCapture={(e) => {
        if (isFresh()) e.stopPropagation();
      }}
      onKeyDown={handleKeyDown}
    >
      {ask.kind === "question" && ask.questions.length > 0 ? (
        <Questions open={open} titleId={titleId} />
      ) : ask.kind === "plan" ? (
        <Plan open={open} titleId={titleId} />
      ) : (
        <Permission open={open} titleId={titleId} />
      )}
      {status === "failed" && (
        <p className={styles.failed} role="alert">
          {t("claude_ask_failed")}
        </p>
      )}
      {slow && (
        <div className={styles.sending} role="status">
          <LoadingLabel label={t("claude_ask_sending")} />
        </div>
      )}
    </Surface>
  );
}

interface PartProps {
  open: OpenAsk;
  titleId: string;
}

/** The card itself says when an answer failed. */
const said = () => {};

function Questions({ open, titleId }: PartProps) {
  const { t } = useTranslation("chat");
  const { ask, step, pick, last, status, choose } = open;
  const { questions } = ask;
  const busy = status === "sending";
  const question = questions[step];
  const atOnce = answersAtOnce(questions);
  const answered = open.given ?? ask.given?.at(-1);

  return (
    <>
      <header className={styles.head}>
        <span className={styles.chip}>{question.header || t("claude_ask_question")}</span>
        {questions.length > 1 && (
          <span className={styles.progress}>
            {t("agent_question_progress", { current: step + 1, total: questions.length })}
          </span>
        )}
      </header>
      {/* The question went on to the next one by itself: this says why. */}
      {answered && (
        <p className={styles.answered} role="status">
          {t("claude_ask_answered", { name: answered.name, answer: answered.answer })}
        </p>
      )}
      <h3 id={titleId} className={styles.title}>
        {question.question}
      </h3>
      {question.multi_select && <p className={styles.hint}>{t("claude_ask_choose_many")}</p>}
      <div className={styles.choices}>
        {question.options.map((option, i) => {
          const picked = pick.labels.includes(option.label);
          return (
            <button
              key={option.label}
              type="button"
              className={styles.choice}
              data-choice
              aria-pressed={atOnce ? undefined : picked}
              disabled={busy}
              onClick={() => choose(option.label)}
            >
              {question.multi_select && (
                <span className={styles.check} data-on={picked || undefined}>
                  {picked && <Icon name="check" size={12} />}
                </span>
              )}
              <span className={styles.choiceText}>
                <span className={styles.choiceLabel}>{option.label}</span>
                {option.description && (
                  <span className={styles.choiceDescription}>{option.description}</span>
                )}
                {option.preview && <pre className={styles.preview}>{option.preview}</pre>}
              </span>
              {!question.multi_select && picked && !atOnce && <Icon name="check" size={14} />}
              {i < 9 && <kbd className={styles.number}>{i + 1}</kbd>}
            </button>
          );
        })}
      </div>
      <Actions>
        <Button variant="ghost" disabled={busy} className={styles.skip} onClick={() => open.answer({ type: "deny" }).catch(said)}>
          {t("agent_question_skip")}
        </Button>
        <span className={styles.gap} />
        {step > 0 && (
          <Button disabled={busy} onClick={open.back}>
            {t("agent_question_back")}
          </Button>
        )}
        {!last && (
          <Button
            variant="primary"
            disabled={busy || answerText(pick) === null}
            onClick={() => open.goOn().catch(said)}
          >
            {t("agent_question_next")}
          </Button>
        )}
        {last && !atOnce && (
          <Button
            variant="primary"
            disabled={busy || answerText(pick) === null}
            onClick={() => open.goOn().catch(said)}
          >
            {t("claude_ask_send")}
          </Button>
        )}
      </Actions>
    </>
  );
}

function Plan({ open, titleId }: PartProps) {
  const { t } = useTranslation("chat");
  const busy = open.status === "sending";
  const { ask } = open;
  const extras = useMemo(() => planExtras(ask.detail), [ask.detail]);
  const { boxRef, read, check } = useReadToEnd<HTMLDivElement>(ask.id);
  const extrasId = useId();
  const hintId = useId();
  return (
    <>
      <header className={styles.head}>
        <span className={styles.chip}>{t("claude_ask_plan")}</span>
      </header>
      <h3 id={titleId} className={styles.title}>
        {t("claude_ask_ready_plan")}
      </h3>
      {ask.plan && (
        <div className={styles.plan} tabIndex={0} role="region" aria-labelledby={titleId}>
          <ClaudeProse content={ask.plan} />
        </div>
      )}
      {extras.length > 0 && (
        <>
          <p id={extrasId} className={styles.extras}>
            {t("claude_ask_plan_extras")}
          </p>
          <div
            ref={boxRef}
            className={styles.detail}
            tabIndex={0}
            role="region"
            aria-labelledby={extrasId}
            onScroll={check}
          >
            <pre className={styles.detailText}>{extras.join("\n")}</pre>
          </div>
        </>
      )}
      {(ask.cut || !read) && (
        <p id={hintId} className={styles.hint}>
          {ask.cut ? t("claude_ask_cut") : t("claude_ask_read_on")}
        </p>
      )}
      <YesOrNo
        open={open}
        busy={busy}
        no={t("claude_ask_keep_planning")}
        yes={t("claude_ask_approve")}
        held={ask.cut || !read ? hintId : undefined}
      />
    </>
  );
}

function Permission({ open, titleId }: PartProps) {
  const { t } = useTranslation("chat");
  const { tool, cut } = open.ask;
  const runs = !tool || workKind(tool) === "command";
  const { text, diff } = useMemo(() => permissionContent(open.ask), [open.ask]);
  const { boxRef, read, check } = useReadToEnd<HTMLDivElement>(open.ask.id);
  const hintId = useId();
  return (
    <>
      <header className={styles.head}>
        <span className={styles.chip}>{t("claude_ask_confirm")}</span>
      </header>
      <h3 id={titleId} className={styles.title}>
        {runs ? t("claude_ask_run") : t("claude_ask_use_tool", { tool })}
      </h3>
      {(text || diff) && (
        <div
          ref={boxRef}
          className={styles.detail}
          tabIndex={0}
          role="region"
          aria-labelledby={titleId}
          onScroll={check}
        >
          {text && <pre className={styles.detailText}>{text}</pre>}
          {diff && <DiffLines file={diff} />}
        </div>
      )}
      {(cut || !read) && (
        <p id={hintId} className={styles.hint}>
          {cut ? t("claude_ask_cut") : t("claude_ask_read_on")}
        </p>
      )}
      <YesOrNo
        open={open}
        busy={open.status === "sending"}
        no={t("claude_ask_deny")}
        yes={t("claude_ask_allow")}
        held={cut || !read ? hintId : undefined}
      />
    </>
  );
}

interface YesOrNoProps {
  open: OpenAsk;
  busy: boolean;
  no: string;
  yes: string;
  /** Id of the text that says why yes is not possible yet. */
  held?: string;
}

function YesOrNo({ open, busy, no, yes, held }: YesOrNoProps) {
  return (
    <Actions>
      <span className={styles.gap} />
      <Button data-choice disabled={busy} onClick={() => open.answer({ type: "deny" }).catch(said)}>
        {no}
      </Button>
      <Button
        variant="primary"
        data-choice
        disabled={busy || held !== undefined}
        aria-describedby={held}
        onClick={() => open.answer({ type: "allow" }).catch(said)}
      >
        {yes}
      </Button>
    </Actions>
  );
}

function Actions({ children }: { children: ReactNode }) {
  return <div className={styles.actions}>{children}</div>;
}
