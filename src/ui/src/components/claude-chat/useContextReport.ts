import { useEffect, useRef, useState } from "react";
import type { ClaudeContextUse } from "../../types/claudeChat";
import { useWhyNotInClaude, type NotInClaude } from "../claude-session/runInClaude";
import { sendClaudePrompt } from "../claude-session/sendClaudePrompt";

/** Claude Code answers this within a moment. */
const GIVE_UP_MS = 15_000;

export interface ContextReportState {
  /** Why Claude Code can't be asked now. */
  why: NotInClaude;
  /** `asking` until the answer is there. */
  state: "idle" | "asking" | "failed";
  ask: () => void;
  /** Where Claude Code compacts from now on: `auto` or tokens. */
  setLimit: (to: string) => void;
}

/** Asks Claude Code for its `/context`, once by itself when nothing is known
 *  and somebody `looks`. It is typed behind the chat: the view stays where it
 *  is. Each answer becomes a part of the conversation, so it is not asked for
 *  without need. */
export function useContextReport(
  sessionId: string,
  context: ClaudeContextUse | undefined,
  looks: boolean,
): ContextReportState {
  const why = useWhyNotInClaude(sessionId);
  // With the report that was there before.
  const [asked, setAsked] = useState<{ after: number | null } | null>(null);
  const [failed, setFailed] = useState(false);
  const known = context?.reported_at_ms ?? null;
  const waits = asked !== null && asked.after === known;

  const type = (line: string) => {
    setFailed(false);
    sendClaudePrompt(sessionId, line).catch((error) => {
      console.error(`Failed to run ${line}:`, error);
      setFailed(true);
      setAsked(null);
    });
  };
  const ask = () => {
    setAsked({ after: known });
    type("/context all");
  };

  const askedItself = useRef(false);
  const shouldAsk = looks && known === null && !asked && !failed && why === null;
  useEffect(() => {
    if (!shouldAsk || askedItself.current) return;
    askedItself.current = true;
    ask();
  });
  useEffect(() => {
    if (!waits) return;
    const timer = setTimeout(() => {
      setAsked(null);
      setFailed(true);
    }, GIVE_UP_MS);
    return () => clearTimeout(timer);
  }, [waits]);

  return {
    why,
    state: waits ? "asking" : failed ? "failed" : "idle",
    ask,
    setLimit: (to) => type(`/autocompact ${to}`),
  };
}
