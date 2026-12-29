import { useImperativeHandle, useRef, useState, type ReactNode, type Ref } from "react";
import { ContextMenu, type ContextMenuItem } from "../shared/ContextMenu";
import { Icon } from "../ui";
import styles from "./ComposerFooter.module.css";

export interface FooterMenuHandle {
  open: () => void;
}

interface FooterMenuProps {
  label: string;
  items: ContextMenuItem[];
  children: ReactNode;
  /** A place on the left, which looks like plain text until it is pointed at. */
  place?: boolean;
  onOpen?: () => void;
  /** It may open soon: the pointer or the focus is on it. */
  onNear?: () => void;
  ref?: Ref<FooterMenuHandle>;
}

/** A value under the message box that opens its choices above it. */
export function FooterMenu({
  label,
  items,
  children,
  place = false,
  onOpen,
  onNear,
  ref,
}: FooterMenuProps) {
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  // The press that closes the menu must not open it again.
  const wasOpen = useRef(false);
  const button = useRef<HTMLButtonElement>(null);
  const show = () => {
    const box = button.current?.getBoundingClientRect();
    if (!box) return;
    setAt({ x: box.left, y: box.top - 6 });
    onOpen?.();
  };
  useImperativeHandle(ref, () => ({ open: show }));
  return (
    <>
      <button
        ref={button}
        type="button"
        className={place ? styles.part : styles.engine}
        title={label}
        aria-haspopup="menu"
        aria-expanded={at !== null}
        onPointerEnter={onNear}
        onFocus={onNear}
        onPointerDown={() => {
          wasOpen.current = at !== null;
        }}
        onClick={() => {
          if (wasOpen.current) setAt(null);
          else show();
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
