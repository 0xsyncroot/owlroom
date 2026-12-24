import { describe, expect, it } from "vitest";
import type { ClaudePromptEntry } from "../../types/claudeChat";
import { findMessage } from "./findMessage";

const T = 1_000_000;
const prompt = (id: string, over: Partial<ClaudePromptEntry> = {}): ClaudePromptEntry => ({
  kind: "prompt",
  id,
  at_ms: T,
  text: "go on",
  images: 0,
  sender: null,
  ...over,
});
const sent = { promptId: "p1", text: "go on", atMs: T };

describe("findMessage", () => {
  it("goes by Claude's own id, not by the same words", () => {
    const entries = [prompt("a", { prompt_id: "p0" }), prompt("b", { prompt_id: "p1" })];
    expect(findMessage(entries, sent, false)).toBe(entries[1]);
  });

  it("asks for older entries only while the message can be in them", () => {
    const later = [prompt("z", { at_ms: T + 60_000, prompt_id: "p9" })];
    expect(findMessage(later, sent, true)).toBe("older");
    expect(findMessage([prompt("y", { at_ms: T - 60_000, prompt_id: "p0" })], sent, true)).toBeNull();
    expect(findMessage([], sent, true)).toBe("older");
    expect(findMessage([], sent, false)).toBeNull();
  });

  it("knows a message without an id by its text, from that time on", () => {
    const entries = [
      prompt("earlier", { at_ms: T - 60_000 }),
      prompt("other", { at_ms: T + 1, prompt_id: "p7" }),
      prompt("it", { at_ms: T + 90_000, text: "go  on\n\n[file]" }),
      prompt("again", { at_ms: T + 95_000 }),
    ];
    expect(findMessage(entries, sent, false)).toBe(entries[2]);
    const tag = { promptId: null, text: "@Mai which rate?", atMs: T };
    const typed = [prompt("t", { text: "+Mai which rate?" })];
    expect(findMessage(typed, tag, false)).toBe(typed[0]);
  });

  it("finds nothing for a message without words", () => {
    expect(findMessage([prompt("a")], { ...sent, text: " " }, false)).toBeNull();
  });
});
