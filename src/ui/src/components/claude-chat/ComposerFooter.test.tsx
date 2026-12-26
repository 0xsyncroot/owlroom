// @vitest-environment happy-dom

import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import type { SessionAgentChoice, SessionAgents } from "../../types/claudeSession";
import { makeEntry } from "../claude-session/testing";
import { useAppStore } from "../../stores/useAppStore";
import type { RemoteConnectionInfo } from "../../types/remote";
import type { Repository } from "../../types/repository";
import type { Workspace } from "../../types/workspace";
import { cleanupUi, renderUi } from "../ui/test-render";
import { ComposerFooter } from "./ComposerFooter";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: host.invoke,
}));

const agentsWith = (over: Record<string, Partial<SessionAgentChoice>> = {}): SessionAgents => ({
  agents: (["claude", "codex", "antigravity"] as const).map((agent) => ({
    agent,
    is_current: agent === "claude",
    installed: true,
    blocked: null,
    limited: false,
    limited_until_ms: null,
    ...over[agent],
  })),
  claude_is_back_ms: null,
});

const show = async (
  over: Partial<Workspace>,
  engine: { model: string | null; effort: string | null } = { model: null, effort: null },
) => {
  const workspace = {
    id: "w1",
    repository_id: "r1",
    branch_name: "main",
    worktree_path: "/home/me/develop/shop",
    remote_connection_id: null,
    in_project: true,
    ...over,
  } as Workspace;
  useAppStore.setState({
    workspaces: [workspace],
    repositories: [{ id: "r1", name: "shop" } as Repository],
    remoteConnections: [{ id: "far", name: "OFFICE-PC" } as RemoteConnectionInfo],
  });
  const { container } = await renderUi(
    <ComposerFooter sessionId="s1" workspaceId="w1" {...engine} />,
  );
  return container.textContent;
};

let agents: SessionAgents;
beforeEach(() => {
  agents = agentsWith();
  host.invoke.mockReset().mockImplementation(async (command) =>
    command === "get_session_agents" ? agents : undefined,
  );
  useAppStore.setState({
    claudeSessions: {},
    claudeSessionEnds: {},
    claudeChats: {},
    claudeRestarting: {},
    claudeViews: {},
    sessionAgents: {},
    sessionHolders: {},
    sessionHandOvers: {},
    sessionSwitchAsked: {},
  });
});
afterEach(cleanupUi);

describe("the line under the message box", () => {
  it("says in which project Claude works, and on which branch", async () => {
    expect(await show({})).toBe("shopmainClaude");
  });

  it("has no branch where there is none", async () => {
    expect(await show({ branch_name: "" })).toBe("shopClaude");
  });

  it("names the machine when it isn't simply this one", async () => {
    expect(await show({ worktree_path: "\\\\wsl.localhost\\Ubuntu-24.04\\root\\shop" })).toBe(
      "shopUbuntu-24.04mainClaude",
    );
    expect(await show({ remote_connection_id: "far" })).toBe("shopOFFICE-PCmainClaude");
  });
});

describe("the menu with who holds the session", () => {
  /** Opens it by the text of its button. */
  const open = async (name: string) => {
    const button = [...document.querySelectorAll("button")].find((b) => b.textContent === name);
    if (!button) throw new Error(`no button ${name} in: ${document.body.textContent}`);
    await act(async () => button.click());
    return button;
  };
  const items = () =>
    [...document.querySelectorAll<HTMLButtonElement>('[role="menu"] button')].map((b) => b.textContent);
  const item = (name: string) => {
    const found = [...document.querySelectorAll<HTMLButtonElement>('[role="menu"] button')].find((b) =>
      b.textContent?.startsWith(name),
    );
    if (!found) throw new Error(`no item ${name} in: ${items().join(", ")}`);
    return found;
  };
  const pick = (name: string) => act(async () => item(name).click());
  const switches = () =>
    host.invoke.mock.calls.filter(([name]) => name === "switch_session_agent").map(([, args]) => args);

  it("has the agents first, and what Claude has below as before", async () => {
    await show({}, { model: "claude-opus-5-5", effort: "high" });
    const button = await open("Opus 5.5High");
    expect(button.title).toBe("Change agent, model or effort");
    const group = document.querySelector('[role="group"]');
    expect(group?.getAttribute("aria-label")).toBe("Agent");
    expect([...(group?.querySelectorAll("button") ?? [])].map((b) => b.textContent)).toEqual([
      "Claude",
      "Codex",
      "Antigravity",
    ]);
    expect(item("Claude").getAttribute("aria-checked")).toBe("true");
    expect(item("Codex").getAttribute("aria-checked")).toBe("false");
    expect(items().slice(3)).toEqual(expect.arrayContaining(["Opus", "Sonnet", "High"]));
  });

  it("says why one can't be chosen, but lets a missing one be tried", async () => {
    agents = agentsWith({
      codex: { installed: false },
      antigravity: { blocked: "AGENT_NEEDS_TRUSTED_CODE" },
    });
    await show({});
    await open("Claude");
    expect(item("Codex").textContent).toBe("CodexNot installed");
    expect(item("Codex").disabled).toBe(false);
    expect(item("Antigravity").textContent).toBe("AntigravityAllow the fork's code first");
    expect(item("Antigravity").disabled).toBe(true);
    await pick("Codex");
    expect(switches()).toEqual([{ chatSessionId: "s1", agent: "codex", stopWork: false }]);
  });

  it("names another agent and its model, and leaves out what is Claude's", async () => {
    useAppStore.setState({
      claudeSessions: { s1: makeEntry({ chat_session_id: "s1", workspace_id: "w1", agent: "codex" }) },
    });
    expect(await show({}, { model: "gpt-5.5-codex", effort: "medium" })).toBe(
      "shopmainCodexgpt-5.5-codexmedium",
    );
    await open("Codexgpt-5.5-codexmedium");
    expect(items()).toEqual(["Claude", "Codex", "Antigravity", "Change model in the terminal"]);
    expect(item("Codex").getAttribute("aria-checked")).toBe("true");
    await pick("Change model in the terminal");
    expect(useAppStore.getState().claudeViews.s1?.chosen).toBe("terminal");
  });

  it("shows who holds a session of another machine, without a choice", async () => {
    useAppStore.setState({
      claudeSessions: {
        s1: makeEntry({ chat_session_id: "s1", workspace_id: "w1", connectionId: "far", agent: "codex" }),
      },
    });
    expect(await show({ remote_connection_id: "far" })).toMatch(/^shop.*OFFICE-PCmainCodex$/);
    await open("Codex");
    expect(items()).toEqual(["Change model in the terminal"]);
    expect(host.invoke.mock.calls.filter(([name]) => name === "get_session_agents")).toEqual([]);
  });
});
