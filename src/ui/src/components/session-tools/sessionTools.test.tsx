// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import type { SlashCommand } from "../../services/tauri";
import { useAppStore } from "../../stores/useAppStore";
import type { Repository } from "../../types/repository";
import type { ServerSeen } from "../../types/sessionOffers";
import type { Workspace } from "../../types/workspace";
import { makeEntry } from "../claude-session/testing";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { ServersModal } from "./ServersModal";
import { openSessionTool, serverGroups, skillGroups } from "./sessionTools";
import { SkillsModal } from "./SkillsModal";

const host = vi.hoisted(() => ({ servers: vi.fn(), commands: vi.fn(), open: vi.fn(), run: vi.fn() }));
vi.mock("../../services/tauri/sessionOffers", () => ({ getSessionServers: host.servers }));
vi.mock("../../services/tauri/slashCommands", () => ({ listSlashCommands: host.commands }));
vi.mock("../sessions/sessionActions", () => ({ openSession: host.open }));
vi.mock("../right-sidebar/overview/useClaudeCommand", () => ({
  useClaudeCommand: () => ({ off: null, run: host.run }),
}));

const server = (name: string, over: Partial<ServerSeen> = {}): ServerSeen => ({
  name,
  kind: "this_computer",
  scope: "everywhere",
  state: "connected",
  tools: 3,
  error: null,
  runs: null,
  ...over,
});
const command = (name: string, over: Partial<SlashCommand> = {}): SlashCommand => ({
  name,
  description: `About ${name}`,
  source: "user",
  group: "skill",
  ...over,
});
const text = () => document.querySelector('[role="dialog"]')?.textContent ?? "";
const press = (name: string) =>
  actUi(() => {
    const found = [...document.querySelectorAll("button")].find((b) => b.textContent?.startsWith(name));
    if (!found) throw new Error(`no ${name} in: ${text()}`);
    found.click();
  });
const show = async (tool: "mcp" | "skills") => {
  openSessionTool(tool, { sessionId: "s1", workspaceId: "w1" });
  await renderUi(tool === "mcp" ? <ServersModal /> : <SkillsModal />);
  await actUi(async () => {});
};

beforeEach(() => {
  for (const one of Object.values(host)) one.mockReset();
  useAppStore.setState({
    activeModal: null,
    chatDrafts: {},
    claudeViews: {},
    claudeSessions: { s1: makeEntry({ chat_session_id: "s1", workspace_id: "w1" }) },
    workspaces: [{ id: "w1", repository_id: "r1", worktree_path: "/home/me/shop" } as Workspace],
    repositories: [{ id: "r1", path: "/home/me/shop" } as Repository],
  });
});
afterEach(cleanupUi);

describe("the MCP servers of a session", () => {
  it("come by where they were set up, those of the project first", () => {
    const groups = serverGroups([
      server("z-mail", { scope: "account" }),
      server("own", { scope: "project_own" }),
      server("blender"),
      server("db", { scope: "project" }),
    ]);
    expect(groups.map(({ group, servers }) => [group, servers.map((s) => s.name)])).toEqual([
      ["project", ["db", "own"]],
      ["everywhere", ["blender"]],
      ["account", ["z-mail"]],
    ]);
  });

  it("shows what is known until all have answered, and why one failed", async () => {
    let answer: (all: ServerSeen[]) => void = () => {};
    host.servers.mockImplementation((_: string, seen: (now: ServerSeen[]) => void) => {
      seen([server("blender", { state: "pending", tools: null })]);
      return new Promise((resolve) => (answer = resolve));
    });
    await show("mcp");
    expect(text()).toContain("/home/me/shop");
    expect(text()).toContain("blenderThis computerConnecting");
    await actUi(() =>
      answer([
        server("blender"),
        server("github", { kind: "web", state: "failed", tools: null, error: "HTTP 500", runs: "api.github.com" }),
        server("slow", { state: "pending", tools: null }),
      ]),
    );
    expect(text()).toContain("blenderThis computer3 tools");
    expect(text()).toContain("githubapi.github.comHTTP 500WebFailed");
    expect(text()).toContain("slowThis computerNo answer");
  });

  it("goes to Claude Code's own page to sign in", async () => {
    host.servers.mockResolvedValue([server("mail", { kind: "web", state: "needs_sign_in", tools: null })]);
    await show("mcp");
    await press("Sign in");
    expect(host.run).toHaveBeenCalledWith("/mcp");
    expect(useAppStore.getState().activeModal).toBeNull();
  });

  it("says that there was no answer, and asks again", async () => {
    vi.spyOn(console, "error").mockImplementationOnce(() => {});
    host.servers.mockRejectedValueOnce("claude ended").mockResolvedValueOnce([]);
    await show("mcp");
    expect(text()).toContain("Claude did not say which servers it has.claude ended");
    await press("Reload");
    expect(text()).toContain("No MCP server is set up for this project.");
  });
});

describe("the skills of a session", () => {
  const all = [
    command("clear", { source: "builtin", group: "command" }),
    command("review", { source: "builtin" }),
    command("deploy", { source: "project", group: "command" }),
    command("notes"),
    command("plug:draw", { source: "plugin", description: "Pictures for a page" }),
  ];

  it("leaves out Claude Code's own commands, and finds by name and text", () => {
    const names = (query: string) =>
      skillGroups(all, query).map(({ group, skills }) => [group, ...skills.map((s) => s.name)]);
    expect(names("")).toEqual([
      ["project", "deploy"],
      ["user", "notes"],
      ["plugin", "plug:draw"],
      ["builtin", "review"],
    ]);
    expect(names("/NOT")).toEqual([["user", "notes"]]);
    expect(names("pictures")).toEqual([["plugin", "plug:draw"]]);
  });

  it("writes the chosen one into the message box", async () => {
    host.commands.mockResolvedValue(all);
    await show("skills");
    expect(host.commands).toHaveBeenCalledWith("/home/me/shop", "w1", "s1");
    expect(text()).toContain("In all projects1/notesAbout notes");
    await press("/notes");
    expect(useAppStore.getState().chatDrafts.s1).toBe("/notes ");
    expect(useAppStore.getState().activeModal).toBeNull();
    expect(host.open).toHaveBeenCalledWith("w1", "s1");
  });
});
