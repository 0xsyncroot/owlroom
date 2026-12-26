import type { TFunction } from "i18next";
import type { AgentBackendConfig } from "../../services/tauri/agentBackends";
import { effectiveHarness } from "../../services/tauri/agentBackends";
import type { SessionAgent } from "../../types/claudeSession";
import { agentName as holderLabel } from "../claude-session/sessionAgent";
import { claudeStatusLabel } from "../claude-session/claudeStatus";
import { resolveSessionBackend } from "../chat/resolveSessionBackend";
import { rowSign, type SessionNeed, type SessionRow } from "./sessionRows";

/** What a waiting session wants, worded as in the session itself. */
export function needText(t: TFunction<"chat">, need: SessionNeed): string {
  const label = claudeStatusLabel(t, { state: "idle", waiting: { ...need, since_ms: 0 } });
  return need.reason === "plan" && need.detail ? `${label}: ${need.detail}` : label;
}

/** "Running", "Needs you"… A stopped agent says so. */
export function stateWord(
  t: TFunction<"dashboard">,
  row: Pick<SessionRow, "state" | "stopped">,
): string {
  switch (row.state) {
    case "needs-you":
      return t("filter_needs_you");
    case "running":
      return t("filter_running");
    case "done":
      return t("count_done");
    case "failed":
      return t("filter_failed");
    case "idle":
      return row.stopped ? t("state_stopped") : t("filter_idle");
  }
}

/** The word beside the dot of a row: its state, or who it waits for. */
export function rowWord(
  t: TFunction<["dashboard", "panel"]>,
  tDashboard: TFunction<"dashboard">,
  row: Pick<SessionRow, "state" | "stopped" | "need" | "taggedMe" | "waitingFor">,
): string {
  if (rowSign(row) !== "tagged") return stateWord(tDashboard, row);
  return row.taggedMe ? t("panel:tagged_here") : t("panel:waiting_for", { people: row.waitingFor });
}

/** The agent's product name; "" until the session's agent is known. */
export function agentName(
  row: Pick<SessionRow, "sessionId" | "claude">,
  s: {
    selectedModelProvider: Record<string, string | undefined>;
    agentBackends: AgentBackendConfig[];
    defaultAgentBackendId: string;
    sessionHolders?: Record<string, SessionAgent>;
  },
): string {
  if (row.claude) return holderLabel((row.sessionId && s.sessionHolders?.[row.sessionId]) || "claude");
  if (!row.sessionId || !s.selectedModelProvider[row.sessionId]) return "";
  const backend = resolveSessionBackend({ ...s, sessionId: row.sessionId });
  if (!backend) return "";
  switch (effectiveHarness(backend)) {
    case "claude_code":
      return "Claude";
    case "codex_app_server":
      return "Codex";
    case "antigravity_acp":
      return "Antigravity";
    case "acp":
      return backend.label;
  }
}
