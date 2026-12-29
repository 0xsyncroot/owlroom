import { memo, type ReactNode } from "react";
import type { AppState } from "../../stores/useAppStore";
import { SignalDot } from "../sessions/SessionDot";
import type { SessionSignal } from "../sessions/sessionRowState";
import styles from "./Sidebar.module.css";

/** The sign at the right end of a session's row: the dot of its state, also
 *  while that session is on screen. A dot that went away there would read as
 *  "it doesn't run". The row's buttons take its place under the mouse. */
export const RowGlyph = memo(function RowGlyph({
  signal,
  children,
}: {
  /** Keep it stable: a new one runs again on every render. */
  signal: (state: AppState) => SessionSignal | null;
  /** Something else than a session's state, while there is no dot. */
  children?: ReactNode;
}) {
  return (
    <span className={styles.rowSign}>
      <SignalDot select={signal} otherwise={children} />
    </span>
  );
});
