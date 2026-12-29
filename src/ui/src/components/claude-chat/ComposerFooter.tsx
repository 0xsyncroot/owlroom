import type { Ref } from "react";
import { useTranslation } from "react-i18next";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../stores/useAppStore";
import { useClaudeCommand } from "../right-sidebar/overview/useClaudeCommand";
import { useSessionAgent } from "../claude-session/sessionAgent";
import { ContextMeter } from "./ContextMeter";
import { EngineMenu } from "./EngineMenu";
import { FooterMenu, type FooterMenuHandle } from "./FooterMenu";
import { PlaceMenus } from "./PlaceMenus";
import { usePermissionMode } from "./usePermissionMode";
import styles from "./ComposerFooter.module.css";

interface ComposerFooterProps {
  sessionId: string;
  workspaceId: string;
  model: string | null;
  effort: string | null;
  /** The menu with the models. */
  modelMenu?: Ref<FooterMenuHandle>;
}

/** How much Claude asks, when it isn't what the session was started with: the
 *  answers differ then, and the terminal shows it all the time too. */
function Mode({ sessionId, workspaceId }: ComposerFooterProps) {
  const { t } = useTranslation("chat");
  const { off } = useClaudeCommand(workspaceId, sessionId);
  const mode = usePermissionMode(sessionId, off);
  const usual = useAppStore((s) => {
    const started = selectClaudeSession(sessionId)(s)?.permission_mode;
    return s.claudeChats[sessionId]?.permission_mode === (started === "bypass" ? "bypassPermissions" : "default");
  });
  if (usual || mode?.type !== "submenu" || !mode.value) return null;
  return (
    <FooterMenu label={t("mode_label")} items={mode.children}>
      <span className={styles.model}>{mode.value}</span>
    </FooterMenu>
  );
}

/** Under the message box: where Claude works, and with what. */
export function ComposerFooter(props: ComposerFooterProps) {
  const { sessionId, workspaceId } = props;
  // What asks only Claude Code is not there for another agent.
  const isClaude = useSessionAgent(sessionId) === "claude";
  return (
    <div className={styles.footer}>
      <span className={styles.place}>
        <PlaceMenus sessionId={sessionId} workspaceId={workspaceId} />
      </span>
      <span className={styles.menus}>
        {isClaude && <Mode {...props} />}
        <EngineMenu {...props} />
        {isClaude && <ContextMeter key={sessionId} sessionId={sessionId} workspaceId={workspaceId} />}
      </span>
    </div>
  );
}
