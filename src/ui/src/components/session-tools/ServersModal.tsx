import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { getSessionServers } from "../../services/tauri/sessionOffers";
import { useAppStore } from "../../stores/useAppStore";
import type { ServerSeen } from "../../types/sessionOffers";
import { agentName, useSessionAgent } from "../claude-session/sessionAgent";
import { useClaudeCommand } from "../right-sidebar/overview/useClaudeCommand";
import { Button, Icon } from "../ui";
import { SessionToolDialog, useToolSession } from "./SessionToolDialog";
import { serverGroups } from "./sessionTools";
import styles from "./SessionTools.module.css";

/** Asks once now, and again with `reload`. An answer to an older question
 *  counts no more. */
function useServers(sessionId: string) {
  const [servers, setServers] = useState<ServerSeen[] | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<unknown>(null);
  const newest = useRef(0);
  const reload = useCallback(() => {
    const ask = ++newest.current;
    const now = (change: () => void) => {
      if (newest.current === ask) change();
    };
    setLoading(true);
    setError(null);
    getSessionServers(sessionId, (seen) => now(() => setServers(seen)))
      .then((all) => now(() => setServers(all)))
      .catch((e) =>
        now(() => {
          console.error("[session-tools] no servers:", e);
          setError(e);
        }),
      )
      .finally(() => now(() => setLoading(false)));
  }, [sessionId]);
  useEffect(() => {
    reload();
    const asks = newest;
    return () => {
      asks.current++;
    };
  }, [reload]);
  return { servers, loading, error, reload };
}

/** The MCP servers that a session has, by where they were set up. */
export function ServersModal() {
  const { t } = useTranslation("panel");
  const { sessionId, workspaceId } = useToolSession();
  const holder = useSessionAgent(sessionId);
  const agent = agentName(holder);
  const { servers, loading, error, reload } = useServers(sessionId);
  const { off, run } = useClaudeCommand(workspaceId, sessionId);
  const inTerminal = () => {
    useAppStore.getState().closeModal();
    run("/mcp");
  };
  const isClaude = holder === "claude";
  return (
    <SessionToolDialog
      title={t("servers_title")}
      about={t("servers_about", { agent })}
      workspaceId={workspaceId}
      count={servers?.length ?? null}
      loading={loading}
      error={error}
      texts={{
        failed: t("servers_failed", { agent }),
        loading: t("servers_loading", { agent }),
        none: t("servers_none"),
      }}
      onReload={reload}
      more={
        isClaude && (
          <Button variant="ghost" disabled={off !== null} title={off ?? undefined} onClick={inTerminal}>
            <Icon name="terminal" />
            {t("servers_manage")}
          </Button>
        )
      }
    >
      <table className={styles.servers}>
        <thead>
          <tr>
            <th scope="col">{t("servers_col_server")}</th>
            <th scope="col">{t("servers_col_type")}</th>
            <th scope="col">{t("servers_col_status")}</th>
          </tr>
        </thead>
        {serverGroups(servers ?? []).map(({ group, servers: list }) => (
          <tbody key={group}>
            <tr>
              <th scope="rowgroup" colSpan={3} className={styles.group}>
                {t(holder === "codex" && group === "account" ? "servers_group_chatgpt" : `servers_group_${group}`)}
              </th>
            </tr>
            {list.map((server) => (
              <ServerRow
                key={`${server.scope}:${server.name}`}
                server={server}
                loading={loading}
                onSignIn={isClaude && off === null ? inTerminal : null}
              />
            ))}
          </tbody>
        ))}
      </table>
    </SessionToolDialog>
  );
}

function ServerRow({
  server,
  loading,
  onSignIn,
}: {
  server: ServerSeen;
  loading: boolean;
  onSignIn: (() => void) | null;
}) {
  const { t } = useTranslation("panel");
  return (
    <tr>
      <td>
        <span className={styles.name}>{server.name}</span>
        {server.runs && <span className={styles.runs}>{server.runs}</span>}
        {server.error && server.state !== "needs_sign_in" && (
          <span className={styles.error} title={server.error}>
            {server.error}
          </span>
        )}
      </td>
      <td className={styles.quiet}>
        {t(`servers_kind_${server.kind}`)}
        {server.scope === "project_own" && <span className={styles.tag}>{t("servers_only_you")}</span>}
      </td>
      <td>
        <Status server={server} loading={loading} onSignIn={onSignIn} />
      </td>
    </tr>
  );
}

function Status({
  server: { state, tools },
  loading,
  onSignIn,
}: {
  server: ServerSeen;
  loading: boolean;
  onSignIn: (() => void) | null;
}) {
  const { t } = useTranslation("panel");
  if (state === "connected") {
    return (
      <span className={styles.status} data-state={state}>
        <Icon name="check" size={14} />
        {tools ? t("servers_tools", { count: tools }) : t("servers_state_connected")}
      </span>
    );
  }
  if (state === "needs_sign_in" && onSignIn) {
    return (
      <Button size="sm" onClick={onSignIn}>
        {t("servers_sign_in")}
      </Button>
    );
  }
  return (
    <span className={styles.status} data-state={state}>
      {(state === "failed" || state === "needs_sign_in") && <Icon name="warning" size={14} />}
      {t(state === "pending" && !loading ? "servers_state_silent" : `servers_state_${state}`)}
    </span>
  );
}
