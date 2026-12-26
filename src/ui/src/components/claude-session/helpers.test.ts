// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import i18n from "../../i18n";
import type { AgentBackendConfig } from "../../services/tauri/agentBackends";
import type { ClaudeWaitReason } from "../../types/claudeSession";
import { claudeKeyAction } from "./claudeKeys";
import { claudeNeedsYou, claudeStatusLabel, claudeStatusState } from "./claudeStatus";
import { classifyOpenError, notSentText } from "./openError";
import { cleanPersonText, otherViewers, ownViewerId, personLabel } from "./people";
import { inSessionOrder } from "./sessionQueue";
import { mayTakeFocus } from "./terminalFocus";
import { isTerminalReply, shouldSend } from "./terminalReplies";
import { makeEntry } from "./testing";
import { resolveSessionSurface } from "./useSessionSurface";

const t = i18n.getFixedT("en", "chat");
const waiting = (reason: ClaudeWaitReason, detail: string | null = null) => ({
  reason,
  detail,
  since_ms: 0,
});

describe("claudeStatus", () => {
  it.each([
    ["Bash: npm test", "Wants to run: npm test"],
    ["Edit: src/a.ts", "Wants to edit: src/a.ts"],
    ["Write: a.md", "Wants to write: a.md"],
    ["WebFetch", "Wants to use WebFetch"],
    ["Task: look", "Wants to use Task: look"],
    [null, "Wants your approval"],
  ])("says what a confirmation is for: %s", (detail, label) => {
    const session = { state: "running" as const, waiting: waiting("confirm", detail) };
    expect(claudeStatusLabel(t, session)).toBe(label);
    expect(claudeStatusState(session)).toBe("needs-you");
  });

  it("shows work over an older result", () => {
    const session = { state: "running" as const, waiting: waiting("done") };
    expect(claudeStatusLabel(t, session)).toBe("Working");
    expect(claudeStatusState(session)).toBe("running");
    expect(claudeStatusState({ ...session, state: "idle" })).toBe("done");
  });

  it("needs a person for a confirmation, a question and a plan only", () => {
    const reasons: ClaudeWaitReason[] = ["confirm", "question", "plan", "done", "failed"];
    expect(reasons.filter((r) => claudeNeedsYou(waiting(r)))).toEqual(["confirm", "question", "plan"]);
  });
});

describe("people", () => {
  it("cleans a name: one line, no control characters, 40 characters", () => {
    expect(cleanPersonText("  NT\n\x1b[31mThuy\t ")).toBe("NT [31mThuy");
    expect(Array.from(cleanPersonText("ệ".repeat(60)))).toHaveLength(40);
  });

  it("joins name and role", () => {
    expect(personLabel({ name: "Mai", role: "BA" })).toBe("Mai - BA");
    expect(personLabel({ name: "Mai", role: "" })).toBe("Mai");
  });

  it("leaves this window out of the others, here and on a paired machine", () => {
    const viewers = [
      { id: "local", name: "Minh", role: "Dev" },
      { id: "c-1", name: "Mai", role: "BA" },
      { id: "c-2", name: "Mai", role: "BA" },
    ];
    const none = { claudeViewerIds: {}, coworkIdentity: null };
    const here = makeEntry({ viewers });
    expect(otherViewers(here, ownViewerId(none, here)).map((v) => v.id)).toEqual(["c-1", "c-2"]);
    const there = makeEntry({ viewers, connectionId: "conn" });
    expect(ownViewerId({ ...none, claudeViewerIds: { conn: "c-2" } }, there)).toBe("c-2");
    const me = { name: "Mai", role: "BA", emoji: "", machine_name: "PC" };
    expect(ownViewerId({ ...none, coworkIdentity: me }, there)).toBe("c-1");
    expect(ownViewerId(none, there)).toBeNull();
  });
});

describe("terminalReplies", () => {
  const replies = ["\x1b[?1;2c", "\x1b[12;40R", "\x1b[0n", "\x1b]11;rgb:1e/1b/18\x07", "\x1bP>|xterm\x1b\\"];
  const keys = ["a", "\r", "\x1b", "\x1b[A", "\x1b[Z", "\x1b\r", "\x7f", "ệ", "\x1b[200~x\x1b[201~"];

  it("tells answers from keys", () => {
    expect(replies.filter((r) => !isTerminalReply(r))).toEqual([]);
    expect(keys.filter(isTerminalReply)).toEqual([]);
  });

  it("always sends keys, and lets one window answer", () => {
    const viewerIds = ["local", "c-1"];
    for (const key of keys) {
      expect(shouldSend(key, { replaying: true, viewerIds, ownId: "c-1" })).toBe(true);
    }
    const reply = replies[0];
    expect(shouldSend(reply, { replaying: false, viewerIds, ownId: "local" })).toBe(true);
    expect(shouldSend(reply, { replaying: false, viewerIds, ownId: "c-1" })).toBe(false);
    expect(shouldSend(reply, { replaying: true, viewerIds: ["local"], ownId: "local" })).toBe(false);
  });

  it("reports focus only for someone who is alone", () => {
    const at = { replaying: false, ownId: "local" };
    expect(shouldSend("\x1b[I", { ...at, viewerIds: ["local"] })).toBe(true);
    expect(shouldSend("\x1b[O", { ...at, viewerIds: ["local", "c-1"] })).toBe(false);
  });
});

describe("claudeKeyAction", () => {
  const press = (init: KeyboardEventInit, selection = false, platform: "windows" | "linux" = "windows") =>
    claudeKeyAction(new KeyboardEvent("keydown", init), {}, platform, selection);

  it("copies a selection with Ctrl+C on Windows, and interrupts without one", () => {
    const ctrlC = { key: "c", code: "KeyC", ctrlKey: true };
    expect(press(ctrlC, true)).toEqual({ kind: "copy" });
    expect(press(ctrlC).kind).toBe("claude");
    expect(press(ctrlC, true, "linux").kind).toBe("claude");
  });

  it("pastes with Ctrl+V on Windows", () => {
    expect(press({ key: "v", code: "KeyV", ctrlKey: true })).toEqual({ kind: "paste" });
  });

  it("makes a new line with Shift+Enter and sends with Enter", () => {
    expect(press({ key: "Enter", code: "Enter", shiftKey: true })).toEqual({ kind: "send", data: "\x1b\r" });
    expect(press({ key: "Enter", code: "Enter" }).kind).toBe("claude");
  });

  it("keeps Escape and Shift+Tab from the app", () => {
    expect(press({ key: "Escape", code: "Escape" })).toEqual({ kind: "claude", keep: true });
    expect(press({ key: "Tab", code: "Tab", shiftKey: true })).toEqual({ kind: "claude", keep: true });
  });

  it("leaves a character that is being composed alone", () => {
    expect(press({ key: "Enter", code: "Enter", shiftKey: true, isComposing: true })).toEqual({
      kind: "claude",
      keep: false,
    });
  });
});

describe("classifyOpenError", () => {
  it.each([
    ["s1 is not a Claude session", false, "other-agent"],
    ["Claude CLI is not installed.", false, "missing-cli"],
    ["Unknown method: open_claude_session", true, "old-peer"],
    ["Session not found", true, "unshared"],
    ["Session not found", false, "error"],
    ["The folder is gone", true, "error"],
  ])("%s (remote: %s) is %s", (message, isRemote, kind) => {
    expect(classifyOpenError(message, isRemote).kind).toBe(kind);
    expect(classifyOpenError(new Error(message), isRemote).kind).toBe(kind);
  });
});

describe("notSentText", () => {
  // The sentences as `claude_sessions/prompt.rs` and its neighbours have them.
  it.each([
    ["Claude is waiting for an answer in its terminal", "Not sent: Claude is asking something"],
    ["Someone is typing in this session.", "someone is typing"],
    ["Claude did not confirm the message. Look at the session before you send it again.", "Check the conversation"],
    ["No response from the server within 600s; it may still have completed the request", "Check the conversation"],
    ["Other messages go in first. Try again in a moment.", "other messages go in first"],
    ["Claude is still starting. Try again in a moment.", "still starting"],
    ["This message is too long. Put it into a file", "too long"],
    ["Attach at most 10 files with 45 MB in all", "at most 10 files"],
    ["Claude ended while starting", "has ended"],
    ["Claude has ended", "has ended"],
    ["Codex does not know this command of Claude Code", "doesn't know this command"],
    ["Session not found", "no longer shared"],
    ["Remote connection c1 is not connected", "connection to that machine is gone"],
    ["Claude did not take the message. Try again.", "did not reach Claude"],
    ["invalid mentioned_files: null", "did not reach Claude"],
  ])("%s", (message, told) => {
    expect(notSentText(t, new Error(message))).toContain(told);
  });
});

describe("inSessionOrder", () => {
  it("waits for the step before, also when it failed", async () => {
    const log: string[] = [];
    let fail = (_: Error) => {};
    const first = inSessionOrder("s", () => new Promise<void>((_, reject) => (fail = reject)));
    const second = inSessionOrder("s", async () => void log.push("second"));
    await inSessionOrder("other", async () => void log.push("other"));
    expect(log).toEqual(["other"]);
    fail(new Error("no"));
    await expect(first).rejects.toThrow("no");
    await second;
    expect(log).toEqual(["other", "second"]);
  });
});

describe("mayTakeFocus", () => {
  afterEach(() => document.body.replaceChildren());
  const focus = (html: string) => {
    document.body.innerHTML = html;
    document.querySelector<HTMLElement>("[data-it]")?.focus();
  };

  it("takes the keyboard from nothing, a chat box or a button", () => {
    expect(mayTakeFocus()).toBe(true);
    focus(`<textarea data-it data-chat-input></textarea>`);
    expect(mayTakeFocus()).toBe(true);
    focus(`<button data-it>x</button>`);
    expect(mayTakeFocus()).toBe(true);
  });

  it("does not take it from a field or a dialog", () => {
    focus(`<input data-it>`);
    expect(mayTakeFocus()).toBe(false);
    focus(`<div role="dialog"><button data-it>x</button></div>`);
    expect(mayTakeFocus()).toBe(false);
  });
});

describe("resolveSessionSurface", () => {
  const noBackends: AgentBackendConfig[] = [];
  const resolve = (over: Partial<Parameters<typeof resolveSessionSurface>[0]>) =>
    resolveSessionSurface({
      sessionId: "s1",
      provider: "anthropic",
      agentBackends: noBackends,
      defaultAgentBackendId: "anthropic",
      otherAgent: false,
      live: false,
      ...over,
    });

  it("opens Claude in its terminal", () => {
    expect(resolve({})).toBe("terminal");
    expect(resolve({ provider: undefined, live: true })).toBe("terminal");
  });

  it("waits until the agent is known", () => {
    expect(resolve({ provider: undefined })).toBe("loading");
  });

  it("keeps the chat for other agents", () => {
    expect(resolve({ provider: "codex" })).toBe("chat");
    expect(resolve({ otherAgent: true, live: true })).toBe("chat");
    expect(resolve({ sessionId: null })).toBe("chat");
  });
});

describe("an older machine", () => {
  it("is known by the message of remote.rs, whatever the app is called", () => {
    for (const app of ["Owlroom", "Coclaude", "Claudette"]) {
      const message = `Update ${app} on BUILD-PC to open this session`;
      expect(classifyOpenError(message, true)).toEqual({ kind: "old-peer" });
    }
  });
});
