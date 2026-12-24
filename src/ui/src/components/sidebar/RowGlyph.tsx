import { memo, useCallback, type ReactNode } from "react";
import { selectClaudeView } from "../../stores/slices/claudeChatSlice";
import type { AppState } from "../../stores/useAppStore";
import { SignalDot } from "../sessions/SessionDot";
import type { SessionSignal } from "../sessions/sessionRowState";
import styles from "./Sidebar.module.css";

/** The session that is open shows its state itself. Only its terminal can
 *  hide that somebody has to do something. */
function unlessSeen(s: AppState, signal: SessionSignal | null, sessionId: string): SessionSignal | null {
  const quiet = !signal || signal.sign === "running" || signal.sign === "done";
  return quiet || selectClaudeView(sessionId)(s) === "chat" ? null : signal;
}

/** The sign at the right end of a session's row: the dot of its state. The
 *  row's buttons take its place under the mouse. */
export const RowGlyph = memo(function RowGlyph({
  signal,
  openId,
  children,
}: {
  /** Keep it stable: a new one runs again on every render. */
  signal: (state: AppState) => SessionSignal | null;
  /** The session of this row that is on screen, if one is. */
  openId: string | null;
  /** Something else than a session's state, while there is no dot. */
  children?: ReactNode;
}) {
  const select = useCallback(
    (s: AppState) => (openId ? unlessSeen(s, signal(s), openId) : signal(s)),
    [signal, openId],
  );
  return (
    <span className={styles.rowSign}>
      <SignalDot select={select} otherwise={children} />
    </span>
  );
});
