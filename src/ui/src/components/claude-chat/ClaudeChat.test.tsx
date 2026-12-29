// @vitest-environment happy-dom

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import type { ClaudeChatEntry } from "../../types/claudeChat";
import { makeEntry } from "../claude-session/testing";
import { EMPTY_CHAT } from "./chatState";
import { ClaudeChat } from "./ClaudeChat";
import { prompt } from "./testing";

let box: HTMLElement;
let root: Root;
beforeEach(() => {
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});
afterEach(() => {
  act(() => root.unmount());
  box.remove();
});

const show = (entries: ClaudeChatEntry[], connectionId: string | null = null) => {
  useAppStore.setState({
    claudeSessions: { s1: { ...makeEntry({ chat_session_id: "s1" }), connectionId } },
  });
  act(() =>
    root.render(
      <ClaudeChat
        sessionId="s1"
        workspaceId="w1"
        chat={{ ...EMPTY_CHAT, status: "ready", started: true, entries }}
        onReload={() => {}}
      >
        {null}
      </ClaudeChat>,
    ),
  );
};
const names = () => Array.from(box.querySelectorAll('[class*="senderName"]'), (e) => e.textContent);

it.each([null, "machine"])("doesn't pass off a message of nobody known as someone's own (%s)", (connection) => {
  show([prompt("p", "Delete it", { unknown_sender: true })], connection);
  expect(names()).toEqual(["Unknown"]);
});

it("says what a lead does before its first message", () => {
  const chat = (id: string, is_lead: boolean) => ({ id, workspace_id: "w1", is_lead }) as ChatSession;
  useAppStore.setState({ sessionsByWorkspace: { w1: [chat("s1", true), chat("s2", false)] } });
  show([]);
  expect(box.textContent).toContain("Claude splits the work and opens the sessions it needs.");
  act(() => useAppStore.setState({ sessionsByWorkspace: { w1: [chat("s1", false)] } }));
  expect(box.textContent).toContain("Send a message to start.");
});

it("needs no name on the person's own", () => {
  show([prompt("p", "Mine")]);
  expect(names()).toEqual([]);
});
