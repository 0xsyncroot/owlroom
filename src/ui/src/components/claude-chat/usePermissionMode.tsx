import { useTranslation } from "react-i18next";
import { setClaudePermissionMode } from "../../services/tauri/claudeChat";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../stores/useAppStore";
import { errorText, waitsInTerminal } from "../claude-session/openError";
import type { ContextMenuItem } from "../shared/ContextMenu";
import { Icon } from "../ui";

/** Claude Code's own names. */
const MODES = ["auto", "default", "acceptEdits", "plan", "bypassPermissions"] as const;

const whyNot = (error: unknown) => {
  if (waitsInTerminal(error)) return "claude_asks_there";
  const text = errorText(error);
  if (text.includes("MODE_NOT_AVAILABLE")) return "mode_not_offered";
  return text.includes("Someone is typing") ? "mode_typing" : "mode_failed";
};

/** How much Claude asks before it acts, as an entry of a menu. `off` says why
 *  it can't be changed now. Null when the session's machine is too old. */
export function usePermissionMode(sessionId: string, off: string | null): ContextMenuItem | null {
  const { t } = useTranslation("chat");
  const mode = useAppStore((s) => s.claudeChats[sessionId]?.permission_mode);
  const bypass = useAppStore((s) => selectClaudeSession(sessionId)(s)?.permission_mode === "bypass");
  if (mode === undefined) return null;
  const choose = async (wanted: string) => {
    if (wanted === mode) return;
    try {
      await setClaudePermissionMode(sessionId, wanted);
    } catch (error) {
      console.error("[claude-chat] Failed to change the permission mode:", error);
      useAppStore.getState().addToast(t(whyNot(error)));
    }
  };
  // Claude goes into this one only when it was started with it.
  const offered = MODES.filter((name) => name !== "bypassPermissions" || bypass || name === mode);
  const current = MODES.find((name) => name === mode);
  return {
    type: "submenu",
    label: t("mode_label"),
    value: current && t(`mode_${current}`),
    icon: <Icon name="permission" />,
    disabled: off !== null,
    disabledReason: off ?? undefined,
    children: offered.map((name) => ({
      label: t(`mode_${name}`),
      checked: name === mode,
      onSelect: () => choose(name),
    })),
  };
}
