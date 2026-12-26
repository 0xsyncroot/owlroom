import i18n from "../../i18n";
import { useAppStore, type AppState } from "../../stores/useAppStore";

type Machines = Pick<AppState, "closedToNewSessions">;

/** Whether this person may open a session on a machine, null for this one. On
 *  a computer that somebody shares only the person there does. */
export const mayOpenSessions = (s: Machines, connectionId: string | null | undefined): boolean =>
  !connectionId || !s.closedToNewSessions.includes(connectionId);

/** The same for the machine that a workspace is on. */
export const mayOpenSessionsIn = (s: Machines & Pick<AppState, "workspaces">, workspaceId: string): boolean =>
  s.closedToNewSessions.length === 0 ||
  mayOpenSessions(s, s.workspaces.find((w) => w.id === workspaceId)?.remote_connection_id);

/** What a shortcut answers, which has no button to leave out. */
export function sayOnlyHostOpens(): void {
  useAppStore.getState().addToast(i18n.t("sidebar:session_only_host_opens"));
}
