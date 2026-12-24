import { Icon } from "../ui";
import { useMachine } from "./machine";
import styles from "./MachineChip.module.css";

/** Whose machine a session runs on, in the machine's colour. */
export function MachineChip({ connectionId }: { connectionId: string }) {
  const { label, style } = useMachine(connectionId);
  if (!label) return null;
  return (
    <span className={styles.chip} style={style} title={label} data-machine-chip="">
      <Icon name="system" size={14} />
      <span className={styles.name}>{label}</span>
    </span>
  );
}
