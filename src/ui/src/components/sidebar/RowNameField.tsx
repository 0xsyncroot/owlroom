import { useRef, useState } from "react";
import { focusChatPrompt } from "../../utils/focusTargets";
import styles from "./Sidebar.module.css";

/** A row's name while it is edited. Enter and leaving save, Escape doesn't. */
export function RowNameField({
  initialValue,
  ariaLabel,
  onSubmit,
  onCancel,
  className = styles.wsNameInput,
}: {
  initialValue: string;
  ariaLabel: string;
  onSubmit: (value: string) => void;
  onCancel: () => void;
  className?: string;
}) {
  const [value, setValue] = useState(initialValue);
  const done = useRef(false);
  const finish = (act: () => void) => {
    if (done.current) return;
    done.current = true;
    act();
  };
  return (
    <input
      className={className}
      value={value}
      onChange={(e) => setValue(e.target.value)}
      onBlur={() => finish(() => onSubmit(value))}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.nativeEvent.isComposing) return;
        if (e.key !== "Enter" && e.key !== "Escape") return;
        const row = e.currentTarget.closest<HTMLElement>("[data-sidebar-row]");
        finish(e.key === "Enter" ? () => onSubmit(value) : onCancel);
        // The arrow keys go on from here. The header has none.
        if (row) row.focus();
        else focusChatPrompt();
      }}
      autoFocus
      onFocus={(e) => e.currentTarget.select()}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.stopPropagation()}
      onPointerDown={(e) => e.stopPropagation()}
      aria-label={ariaLabel}
    />
  );
}
