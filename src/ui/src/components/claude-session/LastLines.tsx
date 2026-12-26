import styles from "./LastLines.module.css";

/** What a program printed before it ended, as it printed it. */
export function LastLines({ text }: { text: string }) {
  return (
    // Longer ones wrap in a narrow window and scroll then, also with the keys.
    <pre className={styles.lines} tabIndex={0}>
      {text}
    </pre>
  );
}
