import { menuOf } from "../sessions/menuGroups";
import type { MenuT } from "../sessions/sessionContextMenu";
import type { ContextMenuItem } from "../shared/ContextMenu";
import { Icon } from "../ui";

type Action = () => void | Promise<void>;

export interface ProjectMenuFacts {
  /** False when its folder is gone. */
  pathValid: boolean;
  /** The person dragged its rows, so they don't sort themselves. */
  manualOrder: boolean;
  factoriesAvailable: boolean;
}

export interface ProjectMenuActions {
  newSession: Action;
  /** Needs the lead's Rust side. */
  newLead?: Action;
  /** Other agents and pinned prompts. */
  newWith?: ContextMenuItem[];
  /** The switch for every session of the project, new ones too. */
  remoteForAll?: {
    on: boolean;
    machineShared: boolean;
    set: (on: boolean) => void | Promise<void>;
  };
  sleepIdle?: SleepIdle;
  importWorktrees: Action;
  newFactory: Action;
  sortAutomatically: Action;
  openFolder: Action;
  copyPath: Action;
  settings: Action;
  relink: Action;
  remove: Action;
}

/** Ends Claude where nobody needs it. Not there when that is nowhere. */
export interface SleepIdle {
  count: number;
  run: Action;
}

const sleepIdleOf = (t: MenuT, idle: SleepIdle | undefined): ContextMenuItem[] =>
  idle && idle.count > 0
    ? [
        {
          label: t("sleep_idle", { count: idle.count }),
          icon: <Icon name="sleep" />,
          onSelect: idle.run,
        },
      ]
    : [];

export function buildProjectMenu(
  t: MenuT,
  facts: ProjectMenuFacts,
  actions: ProjectMenuActions,
  factoryLabels: { create: string; claudeOff: string },
): ContextMenuItem[] {
  const remove: ContextMenuItem = {
    label: t("project_remove"),
    icon: <Icon name="delete" />,
    variant: "danger",
    onSelect: actions.remove,
  };
  const copyPath: ContextMenuItem = {
    label: t("context_copy_working_directory"),
    icon: <Icon name="copy" />,
    onSelect: actions.copyPath,
  };
  const settings: ContextMenuItem = {
    label: t("project_settings"),
    icon: <Icon name="settings" />,
    onSelect: actions.settings,
  };
  if (!facts.pathValid) {
    return menuOf(
      [{ label: t("relink"), icon: <Icon name="link" />, onSelect: actions.relink }],
      [copyPath, settings],
      [remove],
    );
  }
  const { remoteForAll } = actions;
  const remote: ContextMenuItem[] = remoteForAll
    ? [
        {
          label: t("project_remote"),
          icon: <Icon name="remote" />,
          checked: remoteForAll.on,
          disabled: !remoteForAll.machineShared,
          disabledReason: t("session_remote_machine_off"),
          onSelect: () => remoteForAll.set(!remoteForAll.on),
        },
      ]
    : [];
  return menuOf(
    [
      { label: t("new_workspace"), icon: <Icon name="chat-new" />, onSelect: actions.newSession },
      ...(actions.newLead
        ? [{ label: t("session_new_lead"), icon: <Icon name="lead" />, onSelect: actions.newLead }]
        : []),
      ...(actions.newWith?.length
        ? [
            {
              type: "submenu",
              label: t("session_new_with"),
              icon: <Icon name="sub-agent" />,
              children: actions.newWith,
            } satisfies ContextMenuItem,
          ]
        : []),
    ],
    remote,
    sleepIdleOf(t, actions.sleepIdle),
    [
      {
        label: t("context_discover_worktrees"),
        icon: <Icon name="find-repository" />,
        onSelect: actions.importWorktrees,
      },
      {
        label: factoryLabels.create,
        icon: <Icon name="workflow" />,
        disabled: !facts.factoriesAvailable,
        disabledReason: factoryLabels.claudeOff,
        onSelect: actions.newFactory,
      },
      {
        label: t("sort_workspaces_auto"),
        icon: <Icon name="sort" />,
        disabled: !facts.manualOrder,
        disabledReason: t("project_sorted"),
        onSelect: actions.sortAutomatically,
      },
    ],
    [
      {
        label: t("context_open_in_file_manager"),
        icon: <Icon name="folder-open" />,
        onSelect: actions.openFolder,
      },
      copyPath,
      settings,
    ],
    [remove],
  );
}

/** A project on another machine: its folder and settings are there. */
export function buildRemoteProjectMenu(
  t: MenuT,
  { newSession, ...actions }: Pick<ProjectMenuActions, "copyPath"> & {
    /** Missing where only the person at that machine opens sessions. */
    newSession?: ProjectMenuActions["newSession"];
  },
): ContextMenuItem[] {
  return menuOf(
    newSession
      ? [{ label: t("new_workspace_remote"), icon: <Icon name="chat-new" />, onSelect: newSession }]
      : [],
    [{ label: t("context_copy_working_directory"), icon: <Icon name="copy" />, onSelect: actions.copyPath }],
  );
}

export interface ListMenuActions {
  addProject: Action;
  /** The projects a session can start in, in the order of the list. */
  projects: { id: string; name: string }[];
  newSession: (repoId: string) => void | Promise<void>;
  connect: Action;
  sleepIdle?: SleepIdle;
  settings: Action;
}

/** For the empty part of the list and its title. */
export function buildListMenu(t: MenuT, actions: ListMenuActions): ContextMenuItem[] {
  return menuOf(
    [
      { label: t("add_repository"), icon: <Icon name="folder-new" />, onSelect: actions.addProject },
      {
        type: "submenu",
        label: t("session_new_in"),
        icon: <Icon name="chat-new" />,
        disabled: actions.projects.length === 0,
        disabledReason: t("session_new_in_none"),
        children: actions.projects.map(({ id, name }) => ({
          label: name,
          icon: <Icon name="folder" />,
          onSelect: () => actions.newSession(id),
        })),
      },
    ],
    [{ label: t("add_remote"), icon: <Icon name="connect" />, onSelect: actions.connect }],
    sleepIdleOf(t, actions.sleepIdle),
    [{ label: t("settings"), icon: <Icon name="settings" />, onSelect: actions.settings }],
  );
}

export type MachineState = "connected" | "connecting" | "reconnecting" | "offline";

export interface MachineMenuActions {
  connect: Action;
  disconnect: Action;
  stopReconnecting: Action;
  repair: Action;
  forget: Action;
}

export function buildMachineMenu(
  t: MenuT,
  state: MachineState,
  actions: MachineMenuActions,
): ContextMenuItem[] {
  const connect: ContextMenuItem = {
    label: t(state === "connecting" ? "workspace_connecting" : "workspace_connect"),
    icon: <Icon name="connector" />,
    disabled: state === "connecting",
    onSelect: actions.connect,
  };
  const connection: ContextMenuItem[] =
    state === "connected"
      ? [{ label: t("workspace_disconnect"), icon: <Icon name="close" />, onSelect: actions.disconnect }]
      : state === "reconnecting"
        ? [
            connect,
            { label: t("remote_cancel_reconnect"), icon: <Icon name="stop" />, onSelect: actions.stopReconnecting },
          ]
        : [connect];
  return menuOf(
    [...connection, { label: t("machine_repair"), icon: <Icon name="key" />, onSelect: actions.repair }],
    [{ label: t("machine_forget"), icon: <Icon name="delete" />, variant: "danger", onSelect: actions.forget }],
  );
}
