// @vitest-environment happy-dom

import { act } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeContextReport, ClaudeContextUse } from "../../types/claudeChat";
import type { Workspace } from "../../types/workspace";
import { cleanupUi, renderUi } from "../ui/test-render";
import { EMPTY_CHAT, takeEvent, type ClaudeChatState } from "./chatState";
import { ContextMeter } from "./ContextMeter";
import { countOf, limitSteps, sortParts } from "./contextUse";

const sent = vi.hoisted(() => vi.fn<(id: string, line: string) => Promise<void>>());
vi.mock("../claude-session/sendClaudePrompt", () => ({ sendClaudePrompt: sent }));

const report: ClaudeContextReport = {
  at_ms: 1000,
  model: "claude-opus-5-6",
  used: 183_000,
  limit: 400_000,
  parts: [
    { name: "System tools", tokens: 16_000 },
    { name: "Messages", tokens: 108_000 },
    { name: "Free space", tokens: 184_000 },
    { name: "Autocompact buffer", tokens: 33_000 },
    { name: "MCP tools (deferred)", tokens: 247_000 },
  ],
  lists: [{ name: "Skills", items: [{ name: "dataviz", about: "Built-in", tokens: 480 }, { name: "and 53 more", tokens: 7000 }] }],
};

const tell = (context: ClaudeContextUse | undefined) =>
  act(async () =>
    useAppStore.setState({ claudeChats: { s1: { ...EMPTY_CHAT, status: "ready", context } } }),
  );
const works = (state: "running" | "idle") =>
  useAppStore.setState({ claudeSessions: { s1: { state } as never } });

let box: HTMLElement;
const button = (name: string) =>
  [...box.querySelectorAll("button")].find((b) => b.getAttribute("aria-label")?.includes(name))!;
const click = (name: string) => act(async () => button(name).click());
const panel = () => box.querySelector("[role=dialog]")?.textContent ?? null;

beforeEach(async () => {
  sent.mockReset().mockResolvedValue();
  works("idle");
  useAppStore.setState({
    claudeSessionEnds: {},
    workspaces: [{ id: "w1", remote_connection_id: null } as Workspace],
  });
  await tell({ used: 43_000, limit: null, reported_at_ms: null });
  box = (await renderUi(<ContextMeter sessionId="s1" workspaceId="w1" />)).container;
});
afterEach(cleanupUi);

it("makes up no limit, asks Claude Code for it once, and then says it all", async () => {
  expect(box.textContent).toBe("43k");
  await click("43k");
  expect(sent.mock.calls).toEqual([["s1", "/context all"]]);
  expect(panel()).toContain("Asking Claude Code…");
  await tell({ used: 183_000, limit: 400_000, reported_at_ms: 1000, report });
  expect(button("Context:").getAttribute("aria-label")).toBe("Context: 183k of 400k");
  expect(panel()).toContain("46% used");
  expect(panel()).toMatch(/Messages108k27\.0%System tools16k4\.0%Autocompact/);
  expect(panel()).toContain("MCP tools (deferred)247k–");
  expect(panel()).toContain("Skills54");
  await click("Context:");
  await click("Context:");
  expect(sent).toHaveBeenCalledTimes(1);
  await click("Ask Claude Code again");
  expect(sent).toHaveBeenCalledTimes(2);
});

it("waits while Claude works, and asks when the turn is over", async () => {
  await act(async () => works("running"));
  await click("43k");
  expect(sent).not.toHaveBeenCalled();
  expect(panel()).toContain("when this turn ends");
  await act(async () => works("idle"));
  expect(sent).toHaveBeenCalledTimes(1);
});

it("types a new limit into Claude Code, but not into that of somebody else", async () => {
  await tell({ used: 183_000, limit: 400_000, reported_at_ms: 1000, report });
  await click("Context:");
  const select = box.querySelector("select")!;
  await act(async () => {
    select.value = "200000";
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
  expect(sent.mock.calls).toEqual([["s1", "/autocompact 200000"]]);
  await act(async () =>
    useAppStore.setState({ workspaces: [{ id: "w1", remote_connection_id: "far" } as Workspace] }),
  );
  expect(box.querySelector("select")).toBeNull();
});

it("shows nothing for a machine with an older version", async () => {
  await tell(undefined);
  expect(box.innerHTML).toBe("");
});

it("keeps the report that came with an earlier event", () => {
  const use = { used: 1, limit: 400_000, reported_at_ms: 1000 };
  const chat: ClaudeChatState = { ...EMPTY_CHAT, epoch: 1, seq: 1, context: { ...use, report } };
  const event = (seq: number, context: ClaudeContextUse) =>
    ({ ...EMPTY_CHAT, chat_session_id: "s1", epoch: 1, seq, upserts: [], context }) as never;
  const next = takeEvent(chat, event(2, { ...use, used: 2 })).chat;
  expect(next.context).toEqual({ ...use, used: 2, report });
  expect(takeEvent(next, event(3, { ...use, used: 2 })).chat.context).toBe(next.context);
  const other = { used: 3, limit: null, reported_at_ms: null };
  expect(takeEvent(next, event(3, other)).chat.context).toEqual(other);
});

it("sorts and counts what Claude Code names", () => {
  const { filled, room, deferred } = sortParts(report);
  expect(filled.map(({ name }) => name)).toEqual(["Messages", "System tools"]);
  expect(room.map(({ name }) => name)).toEqual(["Autocompact buffer", "Free space"]);
  expect(deferred).toHaveLength(1);
  expect(countOf(report.lists[0].items)).toBe(54);
  expect(limitSteps(250_000)).toContain(250_000);
  expect(limitSteps(400_000).filter((step) => step === 400_000)).toHaveLength(1);
});
