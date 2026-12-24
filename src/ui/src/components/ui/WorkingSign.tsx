import { cx } from "./cx";
import styles from "./WorkingSign.module.css";

/** Four coral dots that turn one step a second: Claude works. For the end of
 *  a conversation, before the line that says what it does. The words beside
 *  it say it to a screen reader. */
export function WorkingSign({ className }: { className?: string }) {
  return (
    <span className={cx(styles.sign, className)} aria-hidden="true" data-working-sign="">
      <i />
      <i />
      <i />
      <i />
    </span>
  );
}
