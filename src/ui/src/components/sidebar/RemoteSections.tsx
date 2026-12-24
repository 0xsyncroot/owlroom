import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { OpenedMenu } from "../sessions/RowMenu";
import { MachineGroup } from "../machines/MachineGroup";
import styles from "../machines/MachineGroup.module.css";
import { useMachine } from "../machines/machine";
import { sharedWithMe } from "../machines/machineSessions";
import { Icon, type IconName } from "../ui";
import { usePacedStore } from "../../hooks/usePacedStore";
import { useAppStore } from "../../stores/useAppStore";
import type { RemoteConnectionInfo } from "../../types/remote";
import type { Workspace } from "../../types/workspace";
import {
  connectRemoteConnection,
  disconnectRemoteConnection,
  forgetRemoteConnection,
  isCertificateMismatch,
  needsRepair,
} from "./remoteConnectionActions";
import { stopReconnecting } from "../../hooks/useRemoteConnectionLifecycle";
import { openRowMenuAt } from "./openRowMenu";
import { buildMachineMenu, type MachineState } from "./projectContextMenu";
import { ProjectHeader } from "./ProjectHeader";
import sidebar from "./Sidebar.module.css";
import { SidebarRows } from "./SidebarRows";
import { WorkspaceRow, type WorkspaceRowActions } from "./WorkspaceRow";

/** Rows of another machine keep its order. */
const NO_DRAG: WorkspaceRowActions = { onPointer: () => {}, justDragged: () => false };
const idOf = (ws: Workspace) => ws.id;

/** "Nearby" (unpaired mDNS servers) and saved remote connections. */
export function RemoteSections({ rowsAbove }: { rowsAbove: number }) {
  const { t } = useTranslation("sidebar");
  const { t: tModals } = useTranslation("modals");
  const discoveredServers = useAppStore((s) => s.discoveredServers);
  const remoteConnections = useAppStore((s) => s.remoteConnections);
  const activeRemoteIds = useAppStore((s) => s.activeRemoteIds);
  const reconnectingRemoteIds = useAppStore((s) => s.reconnectingRemoteIds);
  const openModal = useAppStore((s) => s.openModal);
  const addToast = useAppStore((s) => s.addToast);
  const unpaired = discoveredServers.filter((s) => !s.is_paired);
  const [connectingIds, setConnectingIds] = useState<Set<string>>(new Set());
  const [connectError, setConnectError] = useState<string | null>(null);

  const openPairModal = (
    host: string,
    port: number,
    name: string,
    fingerprintPrefix?: string,
  ) => openModal("pairRemote", { host, port, name, fingerprintPrefix });

  const handleConnect = async (conn: RemoteConnectionInfo) => {
    setConnectError(null);
    setConnectingIds((prev) => new Set(prev).add(conn.id));
    try {
      await connectRemoteConnection(conn.id);
    } catch (e) {
      if (needsRepair(e)) {
        // New certificate (reinstalled, regenerated) or this device's
        // session was revoked. Re-pairing with the server's token updates
        // the same entry.
        openPairModal(conn.host, conn.port, conn.name);
        setConnectError(
          t(
            isCertificateMismatch(e)
              ? "remote_certificate_changed"
              : "remote_needs_repair",
            { name: conn.name },
          ),
        );
      } else {
        setConnectError(String(e));
      }
    } finally {
      setConnectingIds((prev) => {
        const next = new Set(prev);
        next.delete(conn.id);
        return next;
      });
    }
  };

  const handleDisconnect = async (id: string) => {
    try {
      await disconnectRemoteConnection(id);
    } catch (e) {
      addToast(t("remote_action_failed", { error: String(e) }));
    }
  };

  /** Stop background retries; like a disconnect, this turns off
   *  auto-connect until the user connects again. */
  const handleCancelReconnect = async (id: string) => {
    stopReconnecting(id);
    await handleDisconnect(id);
  };

  const handleRemove = async (conn: RemoteConnectionInfo) => {
    stopReconnecting(conn.id);
    try {
      const result = await forgetRemoteConnection(conn.id);
      if (!result.revoked) {
        addToast(
          t("remote_revoke_failed", {
            name: conn.name,
            error: result.revoke_error ?? "",
            reset: tModals("share_reset"),
          }),
        );
      }
    } catch (e) {
      addToast(t("remote_action_failed", { error: String(e) }));
    }
  };

  if (unpaired.length === 0 && remoteConnections.length === 0) return null;

  return (
    <>
      {connectError && <div className={sidebar.connectError}>{connectError}</div>}
      {remoteConnections.map((conn) => (
        <RemoteConnectionGroup
          key={conn.id}
          conn={conn}
          rowsAbove={rowsAbove}
          isActive={activeRemoteIds.includes(conn.id)}
          isConnecting={connectingIds.has(conn.id)}
          isReconnecting={reconnectingRemoteIds.includes(conn.id)}
          onConnect={() => handleConnect(conn)}
          onDisconnect={() => handleDisconnect(conn.id)}
          onCancelReconnect={() => handleCancelReconnect(conn.id)}
          onRemove={() => handleRemove(conn)}
          onRepair={() => openPairModal(conn.host, conn.port, conn.name)}
        />
      ))}
      {unpaired.length > 0 && (
        <div className={sidebar.remoteSection}>
          <div className={`${sidebar.repoHeader} ${sidebar.remoteHeader}`}>
            <span className={`${sidebar.repoName} ${sidebar.sectionLabel}`}>
              {t("nearby_section")}
            </span>
          </div>
          {unpaired.map((server) => (
            <div key={`${server.host}:${server.port}`} className={sidebar.wsItem}>
              <span className={`${sidebar.statusDot} ${sidebar.remoteStatusIdle}`} />
              <div className={sidebar.wsInfo}>
                <span className={sidebar.wsName}>{server.name || server.host}</span>
                <span className={sidebar.wsBranch}>{server.host}</span>
              </div>
              <button
                className={`${sidebar.iconBtn} ${sidebar.smallBtn}`}
                onClick={() =>
                  openPairModal(
                    server.host,
                    server.port,
                    server.name || server.host,
                    server.cert_fingerprint_prefix,
                  )
                }
                title={t("workspace_connect")}
              >
                {t("workspace_connect")}
              </button>
            </div>
          ))}
        </div>
      )}
    </>
  );
}

function RemoteConnectionGroup({
  conn,
  rowsAbove,
  isActive,
  isConnecting,
  isReconnecting,
  onConnect,
  onDisconnect,
  onCancelReconnect,
  onRemove,
  onRepair,
}: {
  conn: RemoteConnectionInfo;
  /** Rows of this machine in the list above. */
  rowsAbove: number;
  isActive: boolean;
  /** A connect the user started is in flight. */
  isConnecting: boolean;
  /** A background reconnect is pending; the user can cancel it. */
  isReconnecting: boolean;
  onConnect: () => void;
  onDisconnect: () => void;
  onCancelReconnect: () => void;
  onRemove: () => void;
  onRepair: () => void;
}) {
  const { t } = useTranslation("sidebar");
  const repositories = useAppStore((s) => s.repositories);
  const workspaces = usePacedStore((s) => s.workspaces);
  const selectedWorkspaceId = useAppStore((s) => s.selectedWorkspaceId);
  const repoCollapsed = useAppStore((s) => s.repoCollapsed);
  const toggleRepoCollapsed = useAppStore((s) => s.toggleRepoCollapsed);
  const menu = useAppStore((s) =>
    s.rowMenu?.kind === "machine" && s.rowMenu.connectionId === conn.id ? s.rowMenu : null,
  );
  const machine = useMachine(conn.id);

  // As text, so that it changes only with the workspaces themselves.
  const mineKey = usePacedStore((s) => {
    const mine = sharedWithMe(s, conn.id);
    return mine && [...mine].sort().join("\n");
  });
  const [othersShown, setOthersShown] = useState(false);
  const { rowsByRepo, others } = useMemo(() => {
    const mine = mineKey === null ? null : new Set(mineKey.split("\n"));
    const rows = new Map<string, Workspace[]>();
    let left = 0;
    for (const ws of workspaces) {
      if (ws.remote_connection_id !== conn.id || ws.status !== "Active") continue;
      if (mine && !mine.has(ws.id)) {
        left += 1;
        if (!othersShown) continue;
      }
      const known = rows.get(ws.repository_id);
      if (known) known.push(ws);
      else rows.set(ws.repository_id, [ws]);
    }
    return { rowsByRepo: rows, others: left };
  }, [workspaces, conn.id, mineKey, othersShown]);
  const allRepos = repositories.filter((r) => r.remote_connection_id === conn.id);
  // A project without a row says nothing while there are others to look at.
  const remoteRepos =
    others > 0 && !othersShown ? allRepos.filter((r) => rowsByRepo.has(r.id)) : allRepos;
  const keep = useMemo(() => [selectedWorkspaceId], [selectedWorkspaceId]);
  const state: MachineState = isConnecting
    ? "connecting"
    : isReconnecting
      ? "reconnecting"
      : isActive
        ? "connected"
        : "offline";
  const away = {
    connecting: t("workspace_connecting"),
    reconnecting: t("machine_reconnecting"),
    offline: t("machine_offline"),
    connected: null,
  }[state];
  const button = (icon: IconName, label: string, onClick: () => void) => (
    <button
      type="button"
      className={styles.button}
      title={label}
      aria-label={label}
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
    >
      <Icon name={icon} size={14} />
    </button>
  );

  return (
    <>
      <MachineGroup
        connectionId={conn.id}
        name={machine.label || conn.name}
        style={machine.style}
        away={away}
        menuOpen={!!menu}
        onContextMenu={(e) => openRowMenuAt(e, { kind: "machine", connectionId: conn.id })}
        buttons={
          <>
            {state === "connected" && button("close", t("workspace_disconnect"), onDisconnect)}
            {(state === "offline" || state === "reconnecting") &&
              button("connector", t("workspace_connect"), onConnect)}
            {state === "reconnecting" && button("stop", t("remote_cancel_reconnect"), onCancelReconnect)}
            {(state === "offline" || state === "reconnecting") &&
              button("delete", t("remote_remove"), onRemove)}
          </>
        }
      >
        {remoteRepos.map((repo) => {
          const collapsed = repoCollapsed[repo.id];
          const rows = rowsByRepo.get(repo.id);
          return (
            <div key={repo.id} className={sidebar.repoGroup}>
              <ProjectHeader repo={repo} collapsed={!!collapsed} onOpen={toggleRepoCollapsed} />
              {!collapsed && rows && (
                <SidebarRows items={rows} keyOf={idOf} rowsAbove={rowsAbove} keep={keep}>
                  {(ws) => (
                    <WorkspaceRow
                      workspaceId={ws.id}
                      selected={selectedWorkspaceId === ws.id}
                      dragEnabled={false}
                      isDragging={false}
                      dropPlacement={null}
                      actions={NO_DRAG}
                    />
                  )}
                </SidebarRows>
              )}
            </div>
          );
        })}
        {allRepos.length === 0 && <div className={styles.empty}>{t("no_remote_repos")}</div>}
        {others > 0 && (
          <div className={styles.others}>
            {t("machine_not_shared", { count: others })}
            <button type="button" aria-expanded={othersShown} onClick={() => setOthersShown(!othersShown)}>
              {t(othersShown ? "machine_hide" : "machine_show")}
            </button>
          </div>
        )}
      </MachineGroup>
      {menu && (
        <OpenedMenu
          menu={menu}
          name={conn.name}
          testId="machine-context-menu"
          items={buildMachineMenu(t, state, {
            connect: onConnect,
            disconnect: onDisconnect,
            stopReconnecting: onCancelReconnect,
            repair: onRepair,
            forget: onRemove,
          })}
        />
      )}
    </>
  );
}
