import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { bandForRatio } from "../chat/contextMeterLogic";
import { formatTokens } from "../chat/formatTokens";
import { useDismiss } from "../claude-session/useDismiss";
import { ContextPanel } from "./ContextPanel";
import { useContextReport } from "./useContextReport";
import styles from "./ContextMeter.module.css";

/** How full the conversation is. A press says with what. */
export function ContextMeter({ sessionId, workspaceId }: { sessionId: string; workspaceId: string }) {
  const { t } = useTranslation("chat");
  const context = useAppStore((s) => s.claudeChats[sessionId]?.context);
  const [open, setOpen] = useState(false);
  const asking = useContextReport(sessionId, context, open);
  const box = useRef<HTMLSpanElement>(null);
  const close = () => setOpen(false);
  useDismiss(box, open ? close : null);
  // The machine that runs it has an older Owlroom.
  if (!context) return null;
  const { used, limit } = context;
  const ratio = limit ? Math.min(1, (used ?? 0) / limit) : null;
  const label =
    ratio === null || !limit
      ? t("claude_context_tokens", { used: formatTokens(used ?? 0) })
      : t("claude_context_of", { used: formatTokens(used ?? 0), limit: formatTokens(limit) });
  return (
    <span
      ref={box}
      className={styles.meter}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !open) return;
        e.stopPropagation();
        close();
      }}
    >
      <button
        type="button"
        className={styles.trigger}
        title={label}
        aria-label={label}
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        {/* Without the limit there is nothing to measure against. */}
        {ratio === null && !!used && <span>{formatTokens(used)}</span>}
        <span className={styles.track}>
          <span
            className={styles.fill}
            data-band={bandForRatio(ratio ?? 0)}
            style={{ width: `${(ratio ?? 0) * 100}%` }}
          />
        </span>
      </button>
      {open && <ContextPanel workspaceId={workspaceId} context={context} asking={asking} />}
    </span>
  );
}
