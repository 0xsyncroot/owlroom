import { describe, expect, it, vi } from "vitest";
import type { ContextMenuItem } from "../shared/ContextMenu";
import {
  buildSessionMenu,
  type MenuT,
  type SessionMenuActions,
  type SessionMenuFacts,
} from "./sessionContextMenu";

const t = ((key: string) => key) as unknown as MenuT;
type Item = Extract<ContextMenuItem, { onSelect: unknown }>;

/** Every item, submenus opened up. A submenu counts by its own label too. */
function all(items: ContextMenuItem[]): { label: string; item?: Item }[] {
  return items.flatMap((item) => {
    if (item.type === "separator" || item.type === "header") return [];
    if (item.type === "submenu") return [{ label: item.label }, ...all(item.children)];
    return [{ label: item.label, item: item as Item }];
  });
}
const labels = (items: ContextMenuItem[]) => all(items).map((i) => i.label);
const find = (items: ContextMenuItem[], label: string) => all(items).find((i) => i.label === label)?.item;

const facts = (over: Partial<SessionMenuFacts> = {}): SessionMenuFacts => ({
  nested: false,
  archived: false,
  sleeping: false,
  running: "claude",
  view: "chat",
  remote: "off",
  archiveDeletesBranch: false,
  ...over,
});

function everything(): SessionMenuActions {
  const plain = [
    "newNested", "rename", "setView", "history", "markUnread", "restart", "stop", "sleep", "wake",
    "openFolder", "openInTerminal", "newTerminalTab", "goToFile", "copyPath", "copyClaudeId",
    "close", "closeOtherNested", "archive", "restore", "delete", "setRemote",
  ];
  return Object.fromEntries(plain.map((name) => [name, vi.fn()])) as SessionMenuActions;
}

describe("the menu of a session row", () => {
  it("offers another session of the project next to one in its folder", () => {
    const top = labels(buildSessionMenu(t, facts({ inProject: true }), everything()));
    expect(top).toContain("new_workspace");
    expect(top).not.toContain("session_new_nested");
  });

  it("loses nothing the workspace row and the session tab offered", () => {
    const top = labels(buildSessionMenu(t, facts(), everything()));
    for (const label of [
      // The old workspace row.
      "context_rename_workspace",
      "context_mark_as_unread",
      "context_sleep_workspace",
      "context_open_in_file_manager",
      "context_open_in_terminal",
      "context_copy_working_directory",
      "context_copy_claude_session_id",
      "archive_workspace",
      "context_delete_workspace",
      // The old "+" and the session's own menu.
      "session_new_nested",
      "session_terminal_tab",
      "session_go_to_file",
      "session_view_terminal",
      "chat:claude_history",
      "session_restart",
      "session_stop",
      "session_remote",
    ]) {
      expect(top).toContain(label);
    }
  });

  it("offers Close on a nested row, and nothing that belongs to the files", () => {
    const actions = everything();
    const items = buildSessionMenu(t, facts({ nested: true }), actions);
    expect(labels(items)).toEqual(expect.arrayContaining(["session_close", "session_close_others"]));
    for (const label of ["archive_workspace", "context_delete_workspace", "context_sleep_workspace", "session_new_nested"]) {
      expect(labels(items)).not.toContain(label);
    }
    find(items, "session_close")?.onSelect();
    expect(actions.close).toHaveBeenCalledOnce();
  });

  it("offers Wake instead of Sleep while it sleeps", () => {
    const items = buildSessionMenu(t, facts({ sleeping: true, running: null }), everything());
    expect(labels(items)).toContain("context_wake_workspace");
    expect(labels(items)).not.toContain("context_sleep_workspace");
    expect(labels(items)).not.toContain("session_restart");
  });

  it("names the branch cost on Archive when archiving deletes the branch", () => {
    const keeps = buildSessionMenu(t, facts(), everything());
    expect(find(keeps, "archive_workspace")?.variant).not.toBe("danger");
    expect(find(keeps, "context_delete_workspace")?.variant).toBe("danger");
    const deletes = buildSessionMenu(t, facts({ archiveDeletesBranch: true }), everything());
    expect(labels(deletes)).not.toContain("archive_workspace");
    // It can't be undone in this mode, so it is red like Delete.
    expect(find(deletes, "context_archive_and_delete_branch")?.variant).toBe("danger");
  });

  it("offers Restore and Delete on an archived row, and nothing that needs its files", () => {
    const items = buildSessionMenu(t, facts({ archived: true, running: null, view: null }), everything());
    expect(labels(items)).toEqual(expect.arrayContaining(["restore_workspace", "delete_workspace"]));
    expect(find(items, "delete_workspace")?.variant).toBe("danger");
    for (const label of ["context_open_in_terminal", "context_sleep_workspace", "archive_workspace", "session_remote"]) {
      expect(labels(items)).not.toContain(label);
    }
  });

  it("has only the items this person has an action for", () => {
    const items = buildSessionMenu(
      t,
      facts({ running: null, view: null }),
      { markUnread: vi.fn(), archive: vi.fn() },
    );
    expect(labels(items)).toEqual(["context_mark_as_unread", "archive_workspace"]);
  });

  it("keeps Rename and says why a lead's name is fixed", () => {
    const items = buildSessionMenu(t, facts(), { ...everything(), rename: undefined, renameDisabledReason: "why" });
    expect(find(items, "context_rename_workspace")).toMatchObject({ disabled: true, disabledReason: "why" });
  });

  it("switches Remote, and opens its panel while something is missing for it", () => {
    const actions = { ...everything(), openRemote: vi.fn() };
    const off = find(buildSessionMenu(t, facts(), actions), "session_remote");
    expect(off).toMatchObject({ checked: false });
    off?.onSelect();
    expect(actions.setRemote).toHaveBeenCalledWith(true);
    find(buildSessionMenu(t, facts({ remote: "on" }), actions), "session_remote")?.onSelect();
    expect(actions.setRemote).toHaveBeenLastCalledWith(false);

    const later = find(buildSessionMenu(t, facts({ remote: "later" }), actions), "session_remote_open");
    // Never a dead entry.
    expect(later?.disabled).toBeFalsy();
    later?.onSelect();
    expect(actions.openRemote).toHaveBeenCalledOnce();
    expect(actions.setRemote).toHaveBeenCalledTimes(2);
  });

  it("has a glyph on every item and shows the shortcuts", () => {
    const items = buildSessionMenu(t, facts(), everything(), { newNested: "Ctrl+T", close: "Ctrl+W" });
    for (const { label, item } of all(items)) if (item) expect(item.icon, label).toBeTruthy();
    expect(find(items, "session_new_nested")?.shortcut).toBe("Ctrl+T");
    expect(find(items, "session_close")?.shortcut).toBe("Ctrl+W");
  });
});
