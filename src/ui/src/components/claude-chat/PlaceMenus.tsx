import { useState } from "react";
import { useTranslation } from "react-i18next";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { open } from "@tauri-apps/plugin-dialog";
import { getRepoWebUrl, listFolderBranches, openInEditor, openUrl } from "../../services/tauri";
import { useAppStore } from "../../stores/useAppStore";
import type { Workspace } from "../../types/workspace";
import { useWhyNotInClaude } from "../claude-session/runInClaude";
import { agentName, useSessionAgent } from "../claude-session/sessionAgent";
import { sendClaudePrompt } from "../claude-session/sendClaudePrompt";
import { useMachine } from "../machines/machine";
import { wslSystem } from "../right-sidebar/overview/overviewModel";
import { useClaudeCommand } from "../right-sidebar/overview/useClaudeCommand";
import { mayOpenSessions } from "../sessions/mayOpenSessions";
import { createNestedSession } from "../sessions/sessionActions";
import { menuOf } from "../sessions/menuGroups";
import type { ContextMenuItem } from "../shared/ContextMenu";
import { createProjectSession } from "../sidebar/workspaceActions";
import { openNewTerminalTab } from "../terminal/terminalTabActions";
import { Icon } from "../ui";
import { FooterMenu } from "./FooterMenu";
import { fileManager, folderName, siteName } from "./place";
import styles from "./ComposerFooter.module.css";

/** More than these are found by their name. */
const MANY = 8;

function useCopy() {
  const { t } = useTranslation("chat");
  return async (text: string) => {
    await writeText(text);
    useAppStore.getState().addToast(t("place_copied"));
  };
}

interface PlaceProps {
  sessionId: string;
  workspace: Workspace;
}

/** The folder that Claude works in. */
function FolderPlace({ sessionId, workspace, name, path }: PlaceProps & { name: string; path: string | null }) {
  const { t } = useTranslation("chat");
  const copy = useCopy();
  const { off, run } = useClaudeCommand(workspace.id, sessionId);
  const isClaude = useSessionAgent(sessionId) === "claude";
  const canBrowse = useAppStore((s) => s.fileDialogAvailable !== false) && isClaude;
  const [site, setSite] = useState<string | null>(null);
  const here = !workspace.remote_connection_id;
  const other = path !== workspace.worktree_path;
  const send = async (command: string) => {
    const folder = await open({ directory: true, multiple: false, defaultPath: path ?? undefined });
    if (typeof folder === "string") run(`${command} ${folder}`);
  };
  const pick = (label: string, command: string): ContextMenuItem => ({
    label,
    icon: <Icon name="folder" />,
    disabled: off !== null,
    disabledReason: off ?? undefined,
    onSelect: () => send(command),
  });
  const copyPath: ContextMenuItem[] = path
    ? [{ label: t("place_copy_path"), icon: <Icon name="copy" />, onSelect: () => copy(path) }]
    : [];
  const items =
    here && path
      ? menuOf(
          [
            {
              label: t("place_show", { app: t(`place_${fileManager()}`) }),
              icon: <Icon name="folder" />,
              onSelect: () => openInEditor(path),
            },
            ...(site && !other
              ? [
                  {
                    label: t("place_open_repository", { site: siteName(site) }),
                    icon: <Icon name="open-external" />,
                    onSelect: () => openUrl(site),
                  },
                ]
              : []),
          ],
          [
            ...copyPath,
            ...(canBrowse
              ? [pick(t("place_change_folder"), "/cd"), pick(t("place_add_folder"), "/add-dir")]
              : []),
          ],
          [
            {
              label: t("place_terminal"),
              icon: <Icon name="terminal" />,
              onSelect: async () => {
                await openNewTerminalTab(workspace.id);
              },
            },
          ],
        )
      : copyPath;
  const shown = (
    <>
      <Icon name="folder" size={14} />
      <span className={styles.name}>{name}</span>
    </>
  );
  if (items.length === 0) return <span className={styles.part} title={name}>{shown}</span>;
  return (
    <FooterMenu
      place
      label={path ?? name}
      items={items}
      onOpen={() => {
        // Not every project has one, and it may have changed.
        if (here) getRepoWebUrl(workspace.repository_id).then(setSite, () => setSite(null));
      }}
    >
      {shown}
    </FooterMenu>
  );
}

/** The machine that Claude works on, when it isn't simply this one. */
function MachinePlace({ workspace }: { workspace: Workspace }) {
  const { t } = useTranslation("chat");
  const connectionId = workspace.remote_connection_id;
  const { label } = useMachine(connectionId ?? "");
  const repositories = useAppStore((s) => s.repositories);
  const closed = useAppStore((s) => s.closedToNewSessions);
  const mayOpen = (id: string | null) => mayOpenSessions({ closedToNewSessions: closed }, id);
  const wsl = connectionId ? null : wslSystem(workspace.worktree_path);
  const name = connectionId ? label : wsl;
  if (!name) return null;
  const others = repositories.filter(
    (repo) => repo.id !== workspace.repository_id && mayOpen(repo.remote_connection_id),
  );
  const items: ContextMenuItem[] = [
    ...(mayOpen(connectionId)
      ? [
          {
            label: t("session_new"),
            icon: <Icon name="add" />,
            onSelect: () => createNestedSession(workspace.id),
          },
        ]
      : []),
    {
      type: "submenu",
      label: t("place_new_in"),
      icon: <Icon name="folder" />,
      disabled: others.length === 0,
      search: others.length > MANY ? t("place_search_projects") : undefined,
      children: others.map((repo) => ({
        label: repo.name,
        icon: <Icon name={repo.remote_connection_id ? "system" : "folder"} />,
        onSelect: () => createProjectSession(repo.id),
      })),
    },
  ];
  return (
    <FooterMenu place label={name} items={items}>
      <Icon name={wsl ? "terminal" : "system"} size={14} />
      <span className={styles.name}>{name}</span>
    </FooterMenu>
  );
}

/** The branch there. Claude switches it, since Claude knows what is open. */
function BranchPlace({ sessionId, workspace, branch, path }: PlaceProps & { branch: string; path: string | null }) {
  const { t } = useTranslation("chat");
  const copy = useCopy();
  const agent = agentName(useSessionAgent(sessionId));
  const isOver = useWhyNotInClaude(sessionId) === "not-running";
  const [branches, setBranches] = useState<string[]>([]);
  const here = !workspace.remote_connection_id && path !== null;
  const ask = async (name: string) => {
    try {
      await sendClaudePrompt(sessionId, t("place_switch_prompt", { branch: name }));
    } catch (error) {
      console.error("Failed to ask for another branch:", error);
      useAppStore.getState().addToast(t("place_switch_failed", { agent }));
    }
  };
  const items: ContextMenuItem[] = [
    ...(here
      ? [
          {
            type: "submenu" as const,
            label: t("place_switch"),
            value: t("place_asks_claude", { agent }),
            icon: <Icon name="branch" />,
            disabled: isOver || branches.length < 2,
            disabledReason: t(isOver ? "place_switch_not_running" : "place_no_other_branch"),
            search: branches.length > MANY ? t("place_search_branches") : undefined,
            children: branches.map((name) => ({
              label: name,
              checked: name === branch,
              disabled: name === branch,
              onSelect: () => ask(name),
            })),
          },
        ]
      : []),
    { label: t("place_copy_branch"), icon: <Icon name="copy" />, onSelect: () => copy(branch) },
  ];
  return (
    <FooterMenu
      place
      label={branch}
      items={items}
      onOpen={() => {
        if (here) listFolderBranches(path).then(setBranches, () => setBranches([]));
      }}
    >
      <Icon name="branch" size={14} />
      <span className={styles.name}>{branch}</span>
    </FooterMenu>
  );
}

/** Where Claude works. */
export function PlaceMenus({ sessionId, workspaceId }: { sessionId: string; workspaceId: string }) {
  const workspace = useAppStore((s) => s.workspaces.find((w) => w.id === workspaceId));
  const project = useAppStore(
    (s) => s.repositories.find((r) => r.id === workspace?.repository_id)?.name,
  );
  const moved = useAppStore((s) => s.claudeChats[sessionId]?.moved_to);
  if (!workspace) return null;
  const name = moved ? folderName(moved.folder) : project;
  const path = moved?.folder ?? workspace.worktree_path ?? null;
  const branch = moved ? moved.branch : workspace.branch_name;
  const props = { sessionId, workspace, path };
  return (
    <>
      {name && <FolderPlace {...props} name={name} />}
      <MachinePlace workspace={workspace} />
      {branch && <BranchPlace {...props} branch={branch} />}
    </>
  );
}
