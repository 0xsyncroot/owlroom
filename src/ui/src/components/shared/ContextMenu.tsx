import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { Icon } from "../ui";

import { useAppStore } from "../../stores/useAppStore";
import { viewportLayoutSize, viewportToFixed } from "../../utils/zoom";
import i18n from "../../i18n";
import { foldText } from "../claude-session/sentPrompts";
import { clampMenuToViewport } from "./contextMenuUtils";
import styles from "./ContextMenu.module.css";

export type ContextMenuItem =
  | {
      type?: "item";
      label: string;
      /** A quiet second line. */
      description?: string;
      onSelect: () => void | Promise<void>;
      icon?: ReactNode;
      shortcut?: string;
      disabled?: boolean;
      /** Shown as the tooltip while the item is disabled, saying why. */
      disabledReason?: string;
      variant?: "default" | "danger";
      /** An item that turns something on or off, and how it stands now. */
      checked?: boolean;
      closeOnSelect?: boolean;
    }
  | { type: "separator" }
  | {
      type: "submenu";
      label: string;
      /** What is chosen in it now. */
      value?: string;
      icon?: ReactNode;
      disabled?: boolean;
      /** Shown as the tooltip while the submenu is disabled, saying why. */
      disabledReason?: string;
      /** A field above many children to find one by its name, and what it says
       *  while it is empty. */
      search?: string;
      children: ContextMenuItem[];
    }
  /// Non-interactive section label. Used by long submenus (e.g. the
  /// "Send to new workspace" model picker) to label groups so the
  /// reader can tell Claude Code curated entries from Pi-discovered
  /// sub-provider blocks. Skipped by hover/keyboard navigation.
  ///
  /// `group`: the label belongs to the items below it, up to the next header
  /// or separator, for a screen reader too.
  | { type: "header"; label: string; group?: boolean };

interface ContextMenuProps {
  x: number;
  y: number;
  items: ContextMenuItem[];
  onClose: () => void;
  /** Opens upwards: `y` is its lower edge. */
  above?: boolean;
  dataTestId?: string;
  /** What the menu is about, for a screen reader. */
  label?: string;
}

function clampToViewport(x: number, y: number, width: number, height: number, above: boolean) {
  if (typeof window === "undefined") return { x, y };
  const fixed = viewportToFixed(x, y);
  const { width: vw, height: vh } = viewportLayoutSize();
  return clampMenuToViewport(fixed.x, above ? fixed.y - height : fixed.y, width, height, vw, vh);
}

// Place the submenu so it stays visually attached to its parent item:
//
//   - Try to open to the right of the parent item. If that would overflow
//     the viewport, flip to the LEFT of the parent menu so the two boxes
//     still touch.
//   - Anchor the submenu's top at the parent item's top (with a 4px nudge
//     for chevron alignment). Don't let `clampMenuToViewport` pull the
//     top up to the viewport edge — that's what produces the "menu floats
//     at top of window" disconnect when the model list is taller than
//     viewport. Instead set an explicit `maxHeight` equal to the space
//     between the anchor and the bottom margin, so the submenu scrolls
//     internally rather than detaching.
function computeSubmenuLayout(
  anchor: { x: number; y: number; parentLeft: number },
  size: { width: number; height: number },
) {
  if (typeof window === "undefined") {
    return { x: anchor.x, y: anchor.y, maxHeight: size.height };
  }
  const margin = 8;
  const { width: vw, height: vh } = viewportLayoutSize();
  // Horizontal: prefer right, fall back to flipping left of the parent menu.
  let x = anchor.x;
  if (x + size.width > vw - margin) {
    const flipped = anchor.parentLeft - size.width;
    x = flipped >= margin ? flipped : Math.max(margin, vw - size.width - margin);
  }
  if (x < margin) x = margin;
  // Near the bottom edge, a submenu that fits the window moves up just
  // enough. It still covers its parent item's height, so the two stay
  // attached.
  if (anchor.y + size.height > vh - margin && size.height <= vh - 2 * margin) {
    return { x, y: vh - margin - size.height, maxHeight: size.height };
  }
  // Vertical: top at anchor.y, cap height to remaining viewport. If the
  // anchor itself is below the bottom margin (shouldn't happen, but
  // defensively), pull it up.
  const y = Math.max(margin, Math.min(anchor.y, vh - margin - 100));
  const maxHeight = Math.max(120, vh - y - margin);
  return { x, y, maxHeight };
}

/** Moves the focus between menu items. False when the key isn't for the menu. */
function moveFocus(key: string, menu: HTMLElement | null, submenu: HTMLElement | null): boolean {
  if (!menu) return false;
  const active = document.activeElement;
  const inSubmenu = submenu?.contains(active) ?? false;
  // These move through the text there.
  if (active instanceof HTMLInputElement && !key.startsWith("Arrow")) return false;
  if (active instanceof HTMLInputElement && active.value && /^Arrow(Left|Right)$/.test(key)) return false;
  if (key === "ArrowRight" || key === "ArrowLeft") {
    if (!submenu) return false;
    const target =
      key === "ArrowLeft" ? menu.querySelector('[aria-expanded="true"]') : submenu.querySelector("input, button:not(:disabled)");
    if (key === "ArrowRight" ? inSubmenu : !inSubmenu) return false;
    (target as HTMLElement | null)?.focus();
    return true;
  }
  const items = [...(inSubmenu && submenu ? submenu : menu).querySelectorAll<HTMLElement>("button:not(:disabled)")];
  const at = items.findIndex((item) => item === active);
  const next = {
    ArrowDown: at + 1,
    ArrowUp: at < 0 ? items.length - 1 : at - 1,
    Home: 0,
    End: items.length - 1,
  }[key];
  if (next === undefined || items.length === 0) return false;
  items[(next + items.length) % items.length].focus();
  return true;
}

/** Puts the items below a header with `group` into a group of its name. */
function grouped(list: ContextMenuItem[], nodes: ReactNode[]): ReactNode[] {
  const all: ReactNode[] = [];
  for (let i = 0; i < list.length; i++) {
    all.push(nodes[i]);
    const header = list[i];
    if (header.type !== "header" || !header.group) continue;
    const from = i + 1;
    while (i + 1 < list.length && list[i + 1].type !== "header" && list[i + 1].type !== "separator") i++;
    all.push(
      <div key={`group:${from}`} role="group" aria-label={header.label}>
        {nodes.slice(from, i + 1)}
      </div>,
    );
  }
  return all;
}

/** The children of a submenu, below a field to find one when there is `label`. */
function Searched({
  label,
  items,
  children,
}: {
  label?: string;
  items: ContextMenuItem[];
  children: (items: ContextMenuItem[]) => ReactNode;
}) {
  const [query, setQuery] = useState("");
  if (!label) return children(items);
  const words = foldText(query.trim());
  const found = items.filter((item) => !("label" in item) || foldText(item.label).includes(words));
  return (
    <>
      <input
        className={styles.search}
        type="search"
        placeholder={label}
        aria-label={label}
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        onKeyDown={(e) => {
          if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
          e.preventDefault();
          e.currentTarget.parentElement?.querySelector<HTMLElement>("button:not(:disabled)")?.click();
        }}
      />
      {children(found)}
    </>
  );
}

export function ContextMenu({
  x,
  y,
  items,
  onClose,
  above = false,
  dataTestId,
  label,
}: ContextMenuProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const submenuRef = useRef<HTMLDivElement>(null);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const mountedRef = useRef(true);
  const [pendingIndex, setPendingIndex] = useState<number | null>(null);
  const [measured, setMeasured] = useState<{ width: number; height: number } | null>(
    null,
  );
  const [openSubmenu, setOpenSubmenu] = useState<{
    index: number;
    x: number;
    y: number;
    parentLeft: number;
  } | null>(null);
  const [submenuMeasured, setSubmenuMeasured] = useState<{
    width: number;
    height: number;
  } | null>(null);

  // More of them may come while it is open.
  const opened = openSubmenu ? items[openSubmenu.index] : undefined;
  const submenuLength = opened?.type === "submenu" ? opened.children.length : 0;

  const itemCount = items.filter((item) => item.type !== "separator").length;
  const separatorCount = items.length - itemCount;

  const estimated = useMemo(
    () => ({ width: 220, height: itemCount * 34 + separatorCount * 9 + 12 }),
    [itemCount, separatorCount],
  );
  const size = measured ?? estimated;
  const clamped = clampToViewport(x, y, size.width, size.height, above);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  // Closing gives the focus back to where it was, unless an item sent it
  // somewhere else.
  useLayoutEffect(() => {
    const before = document.activeElement;
    const container = containerRef.current;
    return () => {
      const now = document.activeElement;
      if (now && now !== document.body && !container?.contains(now)) return;
      if (before instanceof HTMLElement && before.isConnected) before.focus({ preventScroll: true });
    };
  }, []);

  useLayoutEffect(() => {
    const rect = menuRef.current?.getBoundingClientRect();
    if (!rect) return;
    setMeasured((prev) => {
      const next = {
        width: Math.round(rect.width),
        height: Math.round(rect.height),
      };
      if (prev?.width === next.width && prev.height === next.height) return prev;
      return next;
    });
  }, [items]);

  useLayoutEffect(() => {
    if (!openSubmenu) {
      setSubmenuMeasured(null);
      return;
    }
    const box = submenuRef.current;
    if (!box) return;
    setSubmenuMeasured((prev) => {
      const next = {
        width: box.offsetWidth,
        // All of it, also what `maxHeight` hides.
        height: box.scrollHeight + box.offsetHeight - box.clientHeight,
      };
      if (prev?.width === next.width && prev.height === next.height) return prev;
      return next;
    });
  }, [openSubmenu, submenuLength]);

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") {
        e.stopPropagation();
        if (openSubmenu) {
          setOpenSubmenu(null);
        } else {
          onClose();
        }
        return;
      }
      if (moveFocus(e.key, menuRef.current, submenuRef.current)) {
        e.preventDefault();
        e.stopPropagation();
      }
    }
    function onOutside(e: MouseEvent) {
      const target = e.target as Node;
      // Container ref wraps BOTH the parent menu and any open submenu, so a
      // single contains() check keeps the submenu open when the user clicks
      // inside it.
      if (containerRef.current?.contains(target)) return;
      onClose();
    }
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("mousedown", onOutside, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("mousedown", onOutside, true);
    };
  }, [onClose, openSubmenu]);

  const openSubmenuFor = useCallback((index: number) => {
    const btn = itemRefs.current[index];
    if (!btn) return;
    const rect = btn.getBoundingClientRect();
    // Anchor the submenu at the parent item's top-right corner. Vertical
    // adjustment (-4px) lines the first submenu item up with its parent
    // chevron when both menus use 4px padding. We also stash the parent
    // menu's left edge so the submenu can flip leftward when the right
    // side would overflow.
    //
    // Critical: `getBoundingClientRect()` returns visual-frame coords on
    // WebKit when root `zoom !== 1`, but `style.left/top` use the layout
    // frame. Without `viewportToFixed`, setting `left = rect.right`
    // shifts the submenu by a factor of (zoom - 1) — that's the "wildly
    // offset submenu" symptom users see on scaled UIs. The parent menu
    // applies the same conversion via `clampToViewport` -> `viewportToFixed`
    // on the contextmenu MouseEvent coords; do the same for the submenu's
    // rect-derived anchor.
    const parentMenuRect = menuRef.current?.getBoundingClientRect();
    const topRight = viewportToFixed(rect.right, rect.top - 4);
    const parentLeft = viewportToFixed(
      parentMenuRect?.left ?? rect.left,
      0,
    ).x;
    setOpenSubmenu({
      index,
      x: topRight.x,
      y: topRight.y,
      parentLeft,
    });
  }, []);

  const submenuItem =
    openSubmenu !== null && items[openSubmenu.index]?.type === "submenu"
      ? (items[openSubmenu.index] as Extract<ContextMenuItem, { type: "submenu" }>)
      : null;

  // Position the submenu without the y-shift that `clampMenuToViewport`
  // would otherwise apply. The clamp's behaviour is fine for a primary
  // context menu (it pulls a tall menu away from the bottom edge), but
  // for a submenu it visually detaches the popup from its parent item —
  // the user sees a 1000px gap between "Send to new workspace" and the
  // model list. Instead, keep the submenu's top anchored to the parent
  // item's top and cap its max-height so it scrolls internally when it
  // can't fit downward.
  const submenuSize = submenuMeasured ?? { width: 240, height: 200 };
  const submenuLayout = openSubmenu
    ? computeSubmenuLayout(openSubmenu, submenuSize)
    : null;

  const handleItemActivate = async (
    item: Extract<ContextMenuItem, { type?: "item" }>,
    index: number,
  ) => {
    if (item.disabled || pendingIndex !== null) return;
    try {
      setPendingIndex(index);
      await item.onSelect();
      if (item.closeOnSelect !== false) onClose();
    } catch (err) {
      console.error("Context menu action failed:", err);
      useAppStore.getState().addToast(i18n.t("context_menu_action_failed", { error: String(err) }));
    } finally {
      if (mountedRef.current) {
        setPendingIndex(null);
      }
    }
  };

  const renderItems = (
    list: ContextMenuItem[],
    options: {
      isSubmenu: boolean;
      onItemEnter?: (index: number, item: ContextMenuItem) => void;
      assignRef?: (index: number, el: HTMLButtonElement | null) => void;
    },
  ) => {
    const nodes = list.map((item, i) => {
      if (item.type === "separator") {
        return <div key={i} className={styles.separator} role="separator" />;
      }
      if (item.type === "header") {
        return (
          <div
            key={i}
            className={styles.header}
            role="presentation"
            aria-hidden="true"
          >
            {item.label}
          </div>
        );
      }
      if (item.type === "submenu") {
        const submenuOpen =
          !options.isSubmenu && openSubmenu?.index === i;
        return (
          <button
            key={i}
            ref={(el) => options.assignRef?.(i, el)}
            type="button"
            role="menuitem"
            aria-haspopup="menu"
            aria-expanded={submenuOpen}
            className={`${styles.item} ${submenuOpen ? styles.itemActive : ""}`}
            disabled={item.disabled}
            title={item.disabled ? item.disabledReason : undefined}
            onMouseEnter={() => options.onItemEnter?.(i, item)}
            onFocus={() => options.onItemEnter?.(i, item)}
            onClick={() => {
              if (item.disabled) return;
              if (!options.isSubmenu) openSubmenuFor(i);
            }}
          >
            {item.icon ? <span className={styles.icon}>{item.icon}</span> : null}
            <span className={styles.label}>{item.label}</span>
            {item.value ? <span className={styles.shortcut}>{item.value}</span> : null}
            <Icon
              name="chevron-right"
              size={14}
              className={styles.submenuChevron}
            />
          </button>
        );
      }
      const disabled = item.disabled || pendingIndex !== null;
      return (
        <button
          key={i}
          ref={(el) => options.assignRef?.(i, el)}
          type="button"
          role={item.checked === undefined ? "menuitem" : "menuitemcheckbox"}
          aria-checked={item.checked}
          title={item.disabled && item.disabledReason ? item.disabledReason : item.label}
          className={`${styles.item} ${item.variant === "danger" ? styles.danger : ""}`}
          disabled={disabled}
          onMouseEnter={() => options.onItemEnter?.(i, item)}
          onFocus={() => options.onItemEnter?.(i, item)}
          onClick={() => void handleItemActivate(item, i)}
        >
          {item.icon ? <span className={styles.icon}>{item.icon}</span> : null}
          {item.description ? (
            <span className={styles.lines}>
              <span>{item.label}</span>
              <span className={styles.description}>{item.description}</span>
            </span>
          ) : (
            <span className={styles.label}>{item.label}</span>
          )}
          {item.shortcut ? (
            <span className={styles.shortcut} aria-hidden="true">
              {item.shortcut}
            </span>
          ) : null}
          {item.checked ? <Icon name="check" size={14} className={styles.check} /> : null}
        </button>
      );
    });
    return grouped(list, nodes);
  };

  const tree = (
    <div ref={containerRef} className={styles.menuContainer}>
      <div
        ref={menuRef}
        className={styles.menu}
        style={{ left: clamped.x, top: clamped.y }}
        role="menu"
        aria-label={label}
        data-testid={dataTestId}
        onPointerDown={(ev) => ev.stopPropagation()}
        onMouseDown={(ev) => ev.stopPropagation()}
      >
        {renderItems(items, {
          isSubmenu: false,
          assignRef: (i, el) => {
            itemRefs.current[i] = el;
          },
          onItemEnter: (i, item) => {
            if (item.type === "submenu") {
              if (item.disabled) return;
              openSubmenuFor(i);
            } else {
              // Hovering a non-submenu item closes whatever submenu is open
              // so the user can navigate the parent without lingering popups.
              setOpenSubmenu(null);
            }
          },
        })}
      </div>
      {submenuItem && openSubmenu && submenuLayout && (
        <div
          ref={submenuRef}
          className={styles.menu}
          style={{
            left: submenuLayout.x,
            top: submenuLayout.y,
            maxHeight: submenuLayout.maxHeight,
          }}
          role="menu"
          aria-label={submenuItem.label}
          onPointerDown={(ev) => ev.stopPropagation()}
          onMouseDown={(ev) => ev.stopPropagation()}
        >
          <Searched key={openSubmenu.index} label={submenuItem.search} items={submenuItem.children}>
            {(children) =>
              renderItems(children, {
                isSubmenu: true,
                onItemEnter: () => {
                  // Keep submenu open while the cursor is inside it; no-op.
                },
              })
            }
          </Searched>
        </div>
      )}
    </div>
  );

  return typeof document === "undefined"
    ? tree
    : createPortal(tree, document.body);
}
