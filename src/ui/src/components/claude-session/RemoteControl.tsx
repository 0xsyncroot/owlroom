import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeSessionEntry } from "../../types/claudeSession";
import { RemoteScopeSwitches } from "../human-team/RemoteScopeSwitches";
import { setSessionRemote } from "../sessions/sessionActions";
import { shareThisMachine } from "../sidebar/workspaceActions";
import { Button, Surface, Switch } from "../ui";
import { HeaderButton } from "./HeaderButton";
import { anyPersonLabel, otherViewers, ownViewerId } from "./people";
import { useDismiss } from "./useDismiss";
import styles from "./ClaudeSessionHeader.module.css";

/** Who may join this session from another machine, and who has. */
export function RemoteControl({ session }: { session: ClaudeSessionEntry }) {
  const { t } = useTranslation(["chat", "sidebar"]);
  const [open, setOpen] = useState(false);
  // A menu elsewhere asked for the panel: this header is where it lives.
  const asked = useAppStore((s) => s.remotePanelAsked === session.chat_session_id);
  useEffect(() => {
    if (!asked) return;
    setOpen(true);
    useAppStore.getState().askForRemotePanel(null);
  }, [asked]);
  const boxRef = useRef<HTMLDivElement>(null);
  const ownId = useAppStore((s) => ownViewerId(s, session));
  // Nobody gets in while the machine itself isn't shared.
  const on = useAppStore((s) => s.localServerRunning) && session.shared;
  const count = on ? otherViewers(session, ownId).length : 0;
  const close = () => setOpen(false);
  useDismiss(boxRef, open ? close : null);
  return (
    <div className={styles.floating} ref={boxRef}>
      <HeaderButton
        icon="remote"
        label={
          count > 0 ? t("remote_on_people", { count }) : on ? t("claude_tab_shared") : t("claude_share")
        }
        on={open}
        data-remote={on || undefined}
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <span className={styles.remoteWord}>{t("claude_share")}</span>
        {count > 0 && <span className={styles.remoteCount}>{count}</span>}
      </HeaderButton>
      {open && <RemotePanel session={session} on={on} onClose={close} />}
    </div>
  );
}

function RemotePanel({
  session,
  on,
  onClose,
}: {
  session: ClaudeSessionEntry;
  on: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation(["chat", "sidebar"]);
  const panelRef = useRef<HTMLElement>(null);
  const machineShared = useAppStore((s) => s.localServerRunning);
  const ownId = useAppStore((s) => ownViewerId(s, session));
  const people = on ? otherViewers(session, ownId) : [];
  const [busy, setBusy] = useState(false);
  const [switchId, textId, peopleId] = [useId(), useId(), useId()];
  useEffect(() => {
    const before = document.activeElement;
    panelRef.current?.querySelector<HTMLElement>("button:not(:disabled)")?.focus();
    return () => {
      if (before instanceof HTMLElement && before.isConnected) before.focus();
    };
  }, []);

  const run = async (step: () => Promise<unknown>) => {
    if (busy) return;
    setBusy(true);
    await step();
    setBusy(false);
  };
  return (
    <Surface
      ref={panelRef}
      level={3}
      className={styles.sharePanel}
      role="dialog"
      aria-label={t("claude_share")}
      aria-describedby={textId}
      onKeyDown={(e: KeyboardEvent) => {
        if (e.key !== "Escape") return;
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }}
    >
      <div className={styles.shareRow}>
        <label htmlFor={switchId}>{t("sidebar:session_remote_this")}</label>
        <Switch
          id={switchId}
          checked={on}
          disabled={!machineShared}
          onChange={(shared) => void run(() => setSessionRemote(session.chat_session_id, shared))}
        />
      </div>
      <RemoteScopeSwitches workspaceId={session.workspace_id} />
      {!machineShared && (
        <div className={styles.machineOff}>
          <p>{t("remote_machine_off")}</p>
          <Button size="sm" aria-busy={busy} onClick={() => void run(shareThisMachine)}>
            {t("remote_machine_on")}
          </Button>
        </div>
      )}
      {people.length > 0 && (
        <div className={styles.here}>
          <span id={peopleId}>{t("remote_people")}</span>
          <ul aria-labelledby={peopleId}>
            {people.map((viewer) => (
              <li key={viewer.id}>{anyPersonLabel(t, viewer)}</li>
            ))}
          </ul>
        </div>
      )}
      <p id={textId} className={styles.shareText}>
        {t("claude_private")}
      </p>
    </Surface>
  );
}
