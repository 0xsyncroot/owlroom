import { useRef, useState, type ReactNode } from "react";
import { ContextMenu, type ContextMenuItem } from "../shared/ContextMenu";
import { Icon } from "../ui";
import styles from "./ComposerFooter.module.css";

interface FooterMenuProps {
  label: string;
  items: ContextMenuItem[];
  children: ReactNode;
  /** A place on the left, which looks like plain text until it is pointed at. */
  place?: boolean;
  onOpen?: () => void;
}

/** A value under the message box that opens its choices above it. */
export function FooterMenu({ label, items, children, place = false, onOpen }: FooterMenuProps) {
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  // The press that closes the menu must not open it again.
  const wasOpen = useRef(false);
  return (
    <>
      <button
        type="button"
        className={place ? styles.part : styles.engine}
        title={label}
        aria-haspopup="menu"
        aria-expanded={at !== null}
        onPointerDown={() => {
          wasOpen.current = at !== null;
        }}
        onClick={(e) => {
          const box = e.currentTarget.getBoundingClientRect();
          setAt(wasOpen.current ? null : { x: box.left, y: box.top - 6 });
          if (!wasOpen.current) onOpen?.();
          wasOpen.current = false;
        }}
      >
        {children}
        {!place && <Icon name="chevron-down" size={14} />}
      </button>
      {at && (
        <ContextMenu x={at.x} y={at.y} above label={label} items={items} onClose={() => setAt(null)} />
      )}
    </>
  );
}
