import { useCallback, useRef, type CSSProperties, type MouseEvent, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { usePacedStore } from "../../hooks/usePacedStore";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import { SignalDot, SignDot } from "../sessions/SessionDot";
import { Icon } from "../ui";
import { LevelsAbove } from "./levels";
import styles from "./MachineGroup.module.css";
import { machineSummary } from "./machineSessions";
import { useNeededHeight } from "./useNeededHeight";
import { useSelectedInSight } from "./useSelectedInSight";

interface MachineGroupProps {
  /** Null is this machine. */
  connectionId: string | null;
  name: string;
  /** Sets `--person`, for the colour of its sign. */
  style?: CSSProperties;
  /** Why it has no rows now, like "Offline". */
  away?: string | null;
  menuOpen?: boolean;
  onContextMenu: (e: MouseEvent<HTMLElement>) => void;
  buttons?: ReactNode;
  children?: ReactNode;
}

/** The sessions of one machine. The groups share the height of the list, and
 *  each scrolls by itself, so its header stays in sight. */
export function MachineGroup({
  connectionId,
  name,
  style,
  away = null,
  menuOpen = false,
  onContextMenu,
  buttons,
  children,
}: MachineGroupProps) {
  const { t } = useTranslation("sidebar");
  const key = connectionId ?? "local";
  const folded = useAppStore((s) => s.machineFolds[key] === true);
  const toggle = () => useAppStore.getState().toggleMachineFold(key);
  const open = !folded && !away;
  const groupRef = useRef<HTMLDivElement>(null);
  const rowsRef = useRef<HTMLDivElement>(null);
  useNeededHeight(groupRef, rowsRef, open);
  useSelectedInSight(rowsRef);

  const sessions = usePacedStore((s) => machineSummary(s, connectionId).sessions);
  const needYou = usePacedStore((s) => machineSummary(s, connectionId).needYou);
  const needSign = usePacedStore((s) => machineSummary(s, connectionId).needSign);
  const latency = useAppStore((s) => (connectionId ? s.remoteLatency[connectionId] : undefined));
  const signal = useCallback((s: AppState) => machineSummary(s, connectionId).signal, [connectionId]);

  return (
    <div ref={groupRef} className={styles.group} data-machine={key} data-open={open || undefined} style={style}>
      <div
        role="treeitem"
        aria-level={1}
        aria-expanded={open}
        tabIndex={-1}
        data-sidebar-row=""
        data-menu-open={menuOpen || undefined}
        className={styles.header}
        onClick={away ? undefined : toggle}
        onContextMenu={onContextMenu}
      >
        <span className={styles.name} title={name}>
          <span className={styles.title}>{name}</span>
          <Icon name="system" size={14} className={styles.system} />
          {!away && (
            <button
              type="button"
              className={styles.fold}
              data-row-fold=""
              aria-label={t(folded ? "expand_repo_aria" : "collapse_repo_aria", { name })}
              aria-expanded={!folded}
              onClick={(e) => {
                e.stopPropagation();
                toggle();
              }}
            >
              <Icon name={folded ? "chevron-right" : "chevron-down"} size={14} />
            </button>
          )}
          {!away && sessions > 0 && (
            <span className={styles.count} title={t("repo_session_count", { count: sessions })}>
              {sessions}
            </span>
          )}
        </span>
        {away && <span className={styles.away}>{away}</span>}
        {!away && latency !== undefined && (
          <span className={styles.latency} title={t("machine_latency_hint", { name })}>
            {t("machine_latency", { ms: latency < 1 ? "<1" : latency })}
          </span>
        )}
        {!away && needYou > 0 && (
          <span className={styles.needYou} title={t("machine_need_you", { count: needYou })}>
            <SignDot sign={needSign} />
            {needYou}
          </span>
        )}
        {!away && needYou === 0 && folded && <SignalDot select={signal} />}
        {buttons}
      </div>
      {open && (
        <div className={styles.scroller}>
          <div ref={rowsRef} className={styles.rows}>
            <LevelsAbove.Provider value={1}>{children}</LevelsAbove.Provider>
          </div>
        </div>
      )}
    </div>
  );
}

/** The sessions of this machine: a group of their own as soon as there are
 *  other machines in the list. */
export function ThisMachine({
  onContextMenu,
  children,
}: Pick<MachineGroupProps, "onContextMenu" | "children">) {
  const { t } = useTranslation("sidebar");
  const alone = useAppStore((s) => s.remoteConnections.length === 0);
  if (alone) return children;
  return (
    <MachineGroup connectionId={null} name={t("machine_this")} onContextMenu={onContextMenu}>
      {children}
    </MachineGroup>
  );
}
