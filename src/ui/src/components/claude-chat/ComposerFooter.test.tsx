// @vitest-environment happy-dom

import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import type { SessionAgentChoice, SessionAgents } from "../../types/claudeSession";
import type { ModelOffer, SessionModels } from "../../types/sessionOffers";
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

const offer = (id: string, name: string, over: Partial<ModelOffer> = {}): ModelOffer => ({
  value: id,
  id,
  name,
  description: null,
  is_default: false,
  older: false,
  efforts: [],
  ...over,
});

let agents: SessionAgents;
/** Null: the program gives no answer. */
let models: SessionModels | null;
beforeEach(() => {
  agents = agentsWith();
  models = null;
  host.invoke.mockReset().mockImplementation(async (command) => {
    if (command === "get_session_models") {
      if (!models) throw new Error("no answer");
      return models;
    }
    return command === "get_session_agents" ? agents : undefined;
  });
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
    sessionModels: {},
    sessionModelChoices: {},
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

  const running = (agent: "claude" | "codex" | "antigravity", state: "idle" | "running" = "idle") =>
    useAppStore.setState({
      claudeSessions: {
        s1: makeEntry({ chat_session_id: "s1", workspace_id: "w1", agent, state, waiting: null }),
      },
    });
  const calls = (command: string) =>
    host.invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);

  it("lists Claude's models by the names and versions that it gives", async () => {
    models = {
      agent: "claude",
      models: [
        offer("claude-opus-5-6", "Opus 5.6", { value: "opus", efforts: ["low", "high", "max"] }),
        offer("claude-sonnet-5-6", "Sonnet 5.6", { value: "sonnet" }),
        offer("claude-opus-4-8", "Opus 4.8", { older: true }),
      ],
      usual: { model: null, effort: null },
      chosen: { model: null, effort: null },
    };
    running("claude");
    await show({}, { model: "claude-opus-5-6[1m]", effort: "high" });
    await open("Opus 5.6High");
    expect(items().slice(3)).toEqual([
      "Opus 5.6",
      "Sonnet 5.6",
      "More models",
      "Auto",
      "Low",
      "High",
      "Max",
    ]);
    expect(item("Opus 5.6").getAttribute("aria-checked")).toBe("true");
    expect(item("Sonnet 5.6").getAttribute("aria-checked")).toBe("false");
    await pick("Sonnet 5.6");
    expect(JSON.stringify(host.invoke.mock.calls)).toContain("/model sonnet");
    // Known now: the next look at the menu asks nobody.
    await open("Opus 5.6High");
    expect(calls("get_session_models")).toHaveLength(1);
  });

  it("starts Codex again with the model that is chosen", async () => {
    models = {
      agent: "codex",
      models: [
        offer("gpt-6", "GPT-6", { efforts: ["medium", "high"] }),
        offer("gpt-6-mini", "GPT-6 mini", { efforts: ["low", "medium"] }),
      ],
      usual: { model: "gpt-6", effort: "medium" },
      chosen: { model: null, effort: null },
    };
    running("codex");
    await show({}, { model: "gpt-6", effort: "high" });
    await open("Codexgpt-6high");
    expect(items().slice(3)).toEqual([
      "GPT-6",
      "GPT-6 mini",
      "Medium",
      "High",
      "Change model in the terminal",
    ]);
    expect(item("High").getAttribute("aria-checked")).toBe("true");
    // It can't think as much as the one before: its own level then.
    await pick("GPT-6 mini");
    expect(calls("change_session_model")).toEqual([
      { chatSessionId: "s1", agent: "codex", model: "gpt-6-mini", effort: null },
    ]);
  });

  it("does not change the model of one that works", async () => {
    models = {
      agent: "antigravity",
      models: [offer("gemini-4-neon", "Gemini 4 Neon", { efforts: ["low", "high"] })],
      usual: { model: null, effort: null },
      chosen: { model: null, effort: null },
    };
    running("antigravity", "running");
    await show({}, { model: "gemini-4-neon-high", effort: null });
    await open("Antigravitygemini-4-neon-high");
    expect(item("Low").disabled).toBe(true);
    expect(item("Low").title).toBe("Possible once Antigravity is done.");
    expect(item("High").getAttribute("aria-checked")).toBe("true");
  });
});
