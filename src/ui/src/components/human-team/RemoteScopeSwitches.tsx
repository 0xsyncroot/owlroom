import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { Switch } from "../ui";
import { hasSeveralSessions, isScopeOn, setScopeRemote, type RemoteScope } from "./remoteScopes";
import styles from "./RemoteScopeSwitches.module.css";

/** Under the switch of one session: all of its workspace, all of its project.
 *  Nothing when this machine can't do that. */
export function RemoteScopeSwitches({ workspaceId }: { workspaceId: string }) {
  const { t } = useTranslation("panel");
  const known = useAppStore((s) => s.remoteScopes !== null);
  const projectId = useAppStore(
    (s) => s.workspaces.find((w) => w.id === workspaceId)?.repository_id ?? null,
  );
  const several = useAppStore((s) => hasSeveralSessions(s, workspaceId));
  const workspaceOn = useAppStore((s) => isScopeOn(s, { kind: "workspaces", id: workspaceId }));
  const projectOn = useAppStore(
    (s) => !!projectId && isScopeOn(s, { kind: "projects", id: projectId }),
  );
  if (!known) return null;
  return (
    <div className={styles.scopes}>
      {(several || workspaceOn) && (
        <ScopeSwitch
          scope={{ kind: "workspaces", id: workspaceId }}
          label={t("remote_scope_workspace")}
          on={workspaceOn || projectOn}
          // The wider one decides.
          fixed={projectOn}
        />
      )}
      {projectId && (
        <ScopeSwitch
          scope={{ kind: "projects", id: projectId }}
          label={t("remote_scope_project")}
          on={projectOn}
        />
      )}
      {(workspaceOn || projectOn) && <p className={styles.note}>{t("remote_scope_claude_sees")}</p>}
    </div>
  );
}

function ScopeSwitch({
  scope,
  label,
  on,
  fixed = false,
}: {
  scope: RemoteScope;
  label: string;
  on: boolean;
  fixed?: boolean;
}) {
  const id = useId();
  const machineShared = useAppStore((s) => s.localServerRunning);
  const [busy, setBusy] = useState(false);
  return (
    <div className={styles.row}>
      <label htmlFor={id}>{label}</label>
      <Switch
        id={id}
        checked={on && machineShared}
        disabled={!machineShared || fixed || busy}
        onChange={(next) => {
          setBusy(true);
          void setScopeRemote(scope, next).finally(() => setBusy(false));
        }}
      />
    </div>
  );
}
