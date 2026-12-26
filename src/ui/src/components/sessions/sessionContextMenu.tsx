import type { TFunction } from "i18next";
import type { ClaudeView } from "../claude-chat/sessionView";
import type { ContextMenuItem } from "../shared/ContextMenu";
import { Icon, type IconName } from "../ui";
import { menuOf } from "./menuGroups";

export type MenuT = TFunction<["sidebar", "chat"]>;

/** How the session stands. Decides what the menu offers. */
export interface SessionMenuFacts {
  /** A session on the same files as the row above it. */
  nested: boolean;
  archived: boolean;
  sleeping: boolean;
  /** Its Claude, or another agent, is running. */
  running: "claude" | "agent" | null;
  /** What that agent is called, when a session like Claude's has another. */
  agent?: string;
  /** What the main pane shows. Null for an agent without the two views. */
  view: ClaudeView | null;
  /** Whether people on other machines may join. `later`: this machine isn't
   *  shared or Claude isn't running, so its panel has to help first. */
  remote: "on" | "off" | "later";
  /** The messages from before its Claude ran in a terminal are shown. */
  earlierOpen?: boolean;
  /** "Delete branch on archive" is on: Archive can't be undone then. */
  archiveDeletesBranch: boolean;
  /** It works in the project's folder, so a new session there is simply
   *  another one of the project. */
  inProject?: boolean;
}

type Action = () => void | Promise<void>;

/** What this person may do here. An action that is missing has no item. */
export interface SessionMenuActions {
  newNested?: Action;
  /** Needs the lead's Rust side. */
  newLead?: Action;
  /** Other agents and pinned prompts, on the same files. */
  newWith?: ContextMenuItem[];
  setRemote?: (on: boolean) => void | Promise<void>;
  /** Show the session with its Remote panel, which has the missing step. */
  openRemote?: Action;
  /** The switch for every session of the row. Needs its Rust side. */
  remoteForAll?: { on: boolean; set: (on: boolean) => void | Promise<void> };
  rename?: Action;
  /** Why the name can't change; the item stays and says so. */
  renameDisabledReason?: string;
  setView?: (view: ClaudeView) => void;
  history?: Action;
  earlierChat?: Action;
  /** The issue or pull request that belongs to it. */
  link?: { label: string; open: Action };
  markUnread?: Action;
  restart?: Action;
  stop?: Action;
  sleep?: Action;
  wake?: Action;
  openFolder?: Action;
  openInTerminal?: Action;
  newTerminalTab?: Action;
  goToFile?: Action;
  copyPath?: Action;
  copyClaudeId?: Action;
  close?: Action;
  closeOtherNested?: Action;
  archive?: Action;
  restore?: Action;
  delete?: Action;
}

export interface SessionMenuShortcuts {
  newNested?: string;
  close?: string;
}

/** One line, or nothing when there is no action for it. */
function line(
  icon: IconName,
  label: string,
  onSelect: Action | undefined,
  more: Partial<Extract<ContextMenuItem, { type?: "item" }>> = {},
): ContextMenuItem[] {
  return onSelect ? [{ icon: <Icon name={icon} />, label, onSelect, ...more }] : [];
}

function remoteItems(t: MenuT, facts: SessionMenuFacts, actions: SessionMenuActions): ContextMenuItem[] {
  const { setRemote, openRemote, remoteForAll } = actions;
  if (facts.remote === "later") return line("remote", t("session_remote_open"), openRemote);
  if (!setRemote) return [];
  const on = facts.remote === "on";
  const only = (label: string, icon?: IconName): ContextMenuItem => ({
    label,
    icon: icon && <Icon name={icon} />,
    checked: on,
    onSelect: () => setRemote(!on),
  });
  if (!remoteForAll) return [only(t("session_remote"), "remote")];
  return [
    {
      type: "submenu",
      label: t("session_remote"),
      icon: <Icon name="remote" />,
      children: [
        only(t("session_remote_this")),
        {
          label: t("session_remote_all"),
          checked: remoteForAll.on,
          onSelect: () => remoteForAll.set(!remoteForAll.on),
        },
      ],
    },
  ];
}

/** Sleep, archive and delete belong to the copy of the code, so only the
 *  top row has them. */
export function buildSessionMenu(
  t: MenuT,
  facts: SessionMenuFacts,
  actions: SessionMenuActions,
  shortcuts: SessionMenuShortcuts = {},
): ContextMenuItem[] {
  const { nested, archived, running } = facts;
  const top = !nested;
  const copyId = line("copy", t("context_copy_claude_session_id"), actions.copyClaudeId);
  const more = menuOf(
    [
      ...line("folder-open", t("context_open_in_file_manager"), actions.openFolder),
      ...line("terminal", t("context_open_in_terminal"), actions.openInTerminal),
    ],
    [
      ...line("terminal-panel", t("session_terminal_tab"), actions.newTerminalTab),
      ...line("search", t("session_go_to_file"), actions.goToFile),
    ],
    [...line("copy", t("context_copy_working_directory"), actions.copyPath), ...copyId],
  );
  const other = facts.view === "terminal" ? "chat" : "terminal";
  const { setView } = actions;

  const start: ContextMenuItem[] = [
    ...line("chat-new", t(facts.inProject ? "new_workspace" : "session_new_nested"), actions.newNested, { shortcut: shortcuts.newNested }),
    ...line("lead", t("session_new_lead"), actions.newLead),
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
  ];
  const look: ContextMenuItem[] = [
    ...(actions.rename || actions.renameDisabledReason
      ? line("edit", t("context_rename_workspace"), actions.rename ?? (() => {}), {
          disabled: !actions.rename,
          disabledReason: actions.renameDisabledReason,
        })
      : []),
    ...(facts.view && setView
      ? line(other, t(other === "chat" ? "session_view_chat" : "session_view_terminal"), () => setView(other))
      : []),
    ...line("history", t("chat:claude_history"), actions.history),
    ...line(
      facts.earlierOpen ? "arrow-left" : "repeat",
      t(facts.earlierOpen ? "chat:claude_back_to_session" : "chat:claude_earlier_chat"),
      actions.earlierChat,
    ),
    ...line("issue", actions.link?.label ?? "", actions.link?.open),
    ...(top ? line("mail", t("context_mark_as_unread"), actions.markUnread) : []),
  ];
  const agent = facts.agent ?? "Claude";
  const run: ContextMenuItem[] = [
    ...(running === "claude" ? line("refresh", t("session_restart", { agent }), actions.restart) : []),
    ...(running
      ? line("stop", running === "claude" ? t("session_stop", { agent }) : t("session_stop_agent"), actions.stop)
      : []),
  ];

  if (nested) {
    return menuOf(
      look,
      remoteItems(t, facts, actions),
      [...run, ...copyId],
      [
        ...line("close", t("session_close"), actions.close, { shortcut: shortcuts.close }),
        ...line("clear", t("session_close_others"), actions.closeOtherNested),
      ],
    );
  }
  if (archived) {
    return menuOf(look, copyId, [
      ...line("reset", t("restore_workspace"), actions.restore),
      ...line("delete", t("delete_workspace"), actions.delete, { variant: "danger" }),
    ]);
  }
  return menuOf(
    start,
    remoteItems(t, facts, actions),
    look,
    [
      ...run,
      ...(facts.sleeping
        ? line("wake", t("context_wake_workspace"), actions.wake)
        : line("sleep", t("context_sleep_workspace"), actions.sleep)),
    ],
    more.length > 0
      ? [{ type: "submenu", label: t("session_more"), icon: <Icon name="more" />, children: more }]
      : [],
    [
      ...line("close", t("session_close"), actions.close, { shortcut: shortcuts.close }),
      ...line(
        "archive",
        t(facts.archiveDeletesBranch ? "context_archive_and_delete_branch" : "archive_workspace"),
        actions.archive,
        { variant: facts.archiveDeletesBranch ? "danger" : "default" },
      ),
      ...line("delete", t("context_delete_workspace"), actions.delete, { variant: "danger" }),
    ],
  );
}
