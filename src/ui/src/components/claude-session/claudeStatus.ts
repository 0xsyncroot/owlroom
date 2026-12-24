import type { TFunction } from "i18next";
import type { ClaudeSessionEntry, ClaudeWaiting } from "../../types/claudeSession";
import type { AgentStatusState } from "../ui";

type StatusOf = Pick<ClaudeSessionEntry, "state" | "waiting">;

/** The glyph for a live session. */
export function claudeStatusState({ state, waiting }: StatusOf): AgentStatusState {
  switch (waiting?.reason) {
    case "confirm":
    case "question":
      return "needs-you";
    case "plan":
      return "plan";
    case "done":
      return state === "running" ? "running" : "done";
    case "failed":
      return state === "running" ? "running" : "stopped";
    case undefined:
      return state === "running" ? "running" : "idle";
  }
}

/** True while Claude can't go on without a person. */
export function claudeNeedsYou(waiting: ClaudeWaiting | null | undefined): boolean {
  return (
    waiting?.reason === "confirm" || waiting?.reason === "question" || waiting?.reason === "plan"
  );
}

/** "Bash: npm test" → what Claude wants to do, in words. */
function confirmLabel(t: TFunction<"chat">, detail: string | null): string {
  const match = /^([\w.-]+)(?::\s*(.*))?$/.exec(detail?.trim() ?? "");
  if (!match) return detail ? t("claude_wants_approval_detail", { detail }) : t("claude_wants_approval");
  const [, tool, target] = match;
  if (!target) return t("claude_wants_tool", { tool });
  switch (tool) {
    case "Bash":
    case "PowerShell":
      return t("claude_wants_run", { target });
    case "Edit":
    case "MultiEdit":
    case "NotebookEdit":
      return t("claude_wants_edit", { target });
    case "Write":
      return t("claude_wants_write", { target });
    default:
      return t("claude_wants_tool_target", { tool, target });
  }
}

/** The state of a live session in words, for the session and the dashboard. */
export function claudeStatusLabel(t: TFunction<"chat">, { state, waiting }: StatusOf): string {
  if (state === "running" && !claudeNeedsYou(waiting)) return t("claude_status_working");
  switch (waiting?.reason) {
    case "confirm":
      return confirmLabel(t, waiting.detail);
    case "question":
      return waiting.detail
        ? t("claude_status_question_detail", { question: waiting.detail })
        : t("claude_status_question");
    case "plan":
      return t("claude_status_plan");
    case "done":
      return t("claude_status_done");
    case "failed":
      return t("claude_status_failed");
    case undefined:
      return t("claude_status_idle");
  }
}
