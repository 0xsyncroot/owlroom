import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { useTranslation } from "react-i18next";
import { useFactoriesAvailable } from "../../hooks/useFactoriesAvailable";
import { deleteAppSetting, openInEditor } from "../../services/tauri";
import type { OpenRowMenu } from "../../stores/slices/sessionListSlice";
import { useAppStore } from "../../stores/useAppStore";
import { isManualWorkspaceOrder, workspaceOrderModeKey } from "../../utils/workspaceOrdering";
import { launchPinnedPromptInNewWorkspace } from "../chat/pinnedPromptLaunch";
import { isScopeOn, setScopeRemote } from "../human-team/remoteScopes";
import { askForLead } from "../lead/startLead";
import { ContextMenu, type ContextMenuItem } from "../shared/ContextMenu";
import { buildListMenu, buildProjectMenu, buildRemoteProjectMenu } from "../sidebar/projectContextMenu";
import { createProjectSession } from "../sidebar/workspaceActions";
import { mayOpenSessions } from "./mayOpenSessions";
import { sessionNameIn } from "./sessionName";
import { countIdle, sleepIdle } from "./sleepIdle";
import { useNewSessionItems } from "./useNewSessionItems";
import { useSessionMenu } from "./useSessionMenu";

/** The menu that was opened with a right click, the menu key or the "…" of a
 *  row, or from the header. One for all of them, since several headers are
 *  mounted at once. A machine's menu is drawn where its connection is
 *  handled. */
export function RowMenu() {
  const menu = useAppStore((s) => s.rowMenu);
  if (!menu) return null;
  // A new menu starts over: what it loads belongs to its row.
  const key = `${menu.x},${menu.y}`;
  switch (menu.kind) {
    case "session":
      return <SessionRowMenu key={`${menu.workspaceId}:${menu.sessionId}:${key}`} menu={menu} />;
    case "project":
      return <ProjectRowMenu key={`${menu.repoId}:${key}`} menu={menu} />;
    case "list":
      return <ListMenu key={key} menu={menu} />;
    case "machine":
      return null;
  }
}

type MenuOf<K extends OpenRowMenu["kind"]> = Extract<OpenRowMenu, { kind: K }>;

export function OpenedMenu({
  menu,
  items,
  name,
  testId,
}: {
  menu: OpenRowMenu;
  items: ContextMenuItem[];
  name?: string;
  testId: string;
}) {
  const { t } = useTranslation("sidebar");
  const close = useAppStore((s) => s.closeRowMenu);
  if (items.length === 0) return null;
  return (
    <ContextMenu
      x={menu.x}
      y={menu.y}
      items={items}
      onClose={close}
      label={name ? t("session_menu_aria", { name }) : t("session_more")}
      dataTestId={testId}
    />
  );
}

function SessionRowMenu({ menu }: { menu: MenuOf<"session"> }) {
  const items = useSessionMenu(menu.workspaceId, menu.sessionId, menu.place);
  const name = useAppStore((s) => {
    const ws = s.workspaces.find((w) => w.id === menu.workspaceId);
    return ws && sessionNameIn(s, menu.workspaceId, menu.sessionId);
  });
  return <OpenedMenu menu={menu} items={items} name={name} testId="workspace-context-menu" />;
}

function ProjectRowMenu({ menu }: { menu: MenuOf<"project"> }) {
  const { t } = useTranslation(["sidebar", "chat"]);
  const { t: tFactory } = useTranslation("factory");
  const { repoId } = menu;
  const repo = useAppStore((s) => s.repositories.find((r) => r.id === repoId));
  const manualOrder = useAppStore((s) => isManualWorkspaceOrder(s.manualWorkspaceOrderByRepo, repoId));
  const factoriesAvailable = useFactoriesAvailable();
  const scopesKnown = useAppStore((s) => s.remoteScopes !== null);
  const open = useAppStore((s) => isScopeOn(s, { kind: "projects", id: repoId }));
  const machineShared = useAppStore((s) => s.localServerRunning);
  const idle = useAppStore((s) => countIdle(s, repoId));
  const mayAdd = useAppStore((s) => mayOpenSessions(s, repo?.remote_connection_id));
  const newWith = useNewSessionItems(
    repoId,
    (model) => void createProjectSession(repoId, model),
    (pin) => launchPinnedPromptInNewWorkspace(pin, repoId),
  );
  if (!repo) return null;
  const store = useAppStore.getState();
  const newSession = () => createProjectSession(repoId);
  const copyPath = async () => {
    await writeText(repo.path);
    store.addToast(t("context_copied_working_directory"));
  };
  const items = repo.remote_connection_id
    ? buildRemoteProjectMenu(t, { newSession: mayAdd ? newSession : undefined, copyPath })
    : buildProjectMenu(
        t,
        { pathValid: repo.path_valid, manualOrder, factoriesAvailable },
        {
          newSession,
          newWith,
          newLead: scopesKnown ? () => askForLead({ repoId }) : undefined,
          remoteForAll:
            scopesKnown
              ? {
                  on: open && machineShared,
                  machineShared,
                  set: (on) => setScopeRemote({ kind: "projects", id: repoId }, on),
                }
              : undefined,
          sleepIdle: { count: idle, run: () => sleepIdle(repoId) },
          importWorktrees: () => store.openModal("importWorktrees", { repoId }),
          newFactory: () => store.openModal("createFactory", { repoId }),
          sortAutomatically: async () => {
            await deleteAppSetting(workspaceOrderModeKey(repoId));
            store.clearManualWorkspaceOrder(repoId);
          },
          openFolder: () => openInEditor(repo.path),
          copyPath,
          settings: () => store.openSettings(`repo:${repoId}`),
          relink: () => store.openModal("relinkRepo", { repoId, repoName: repo.name }),
          remove: () => store.openModal("removeRepo", { repoId, repoName: repo.name }),
        },
        { create: tFactory("create.menu"), claudeOff: tFactory("create.claude_off") },
      );
  return <OpenedMenu menu={menu} items={items} name={repo.name} testId="repo-context-menu" />;
}

function ListMenu({ menu }: { menu: MenuOf<"list"> }) {
  const { t } = useTranslation(["sidebar", "chat"]);
  const repositories = useAppStore((s) => s.repositories);
  const idle = useAppStore((s) => countIdle(s));
  const store = useAppStore.getState();
  const items = buildListMenu(t, {
    addProject: () => store.openModal("addRepo"),
    projects: repositories.filter((r) => !r.remote_connection_id && r.path_valid),
    newSession: (repoId) => createProjectSession(repoId),
    connect: () => store.openModal("addRemote"),
    sleepIdle: { count: idle, run: () => sleepIdle() },
    settings: () => store.openSettings(),
  });
  return <OpenedMenu menu={menu} items={items} testId="sidebar-context-menu" />;
}
