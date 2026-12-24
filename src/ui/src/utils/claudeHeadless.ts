import type { Model } from "../components/chat/modelRegistry";

/**
 * Whether Claudette may run Claude without a terminal (`claude -p`). This
 * build talks to Claude only through its native CLI, so anything that needs
 * Claude in the background is off. The one switch every entry point reads.
 */
export const CLAUDE_HEADLESS_ENABLED: boolean = false;

/** What the registry calls Claude Code's own harness; curated Claude models
 *  carry no harness at all. */
const CLAUDE_CODE_HARNESS = "claude_code";

/** Whether any model on offer runs in the background: another agent's
 *  harness (Codex, Antigravity, Pi), or Claude's own when that is enabled. */
export function canRunInBackground(
  registry: readonly Pick<Model, "runtimeHarness">[],
  claudeHeadless: boolean = CLAUDE_HEADLESS_ENABLED,
): boolean {
  return (
    claudeHeadless ||
    registry.some((m) => m.runtimeHarness !== undefined && m.runtimeHarness !== CLAUDE_CODE_HARNESS)
  );
}
