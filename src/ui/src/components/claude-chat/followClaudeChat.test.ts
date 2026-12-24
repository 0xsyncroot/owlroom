import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const calls = vi.hoisted(() => ({
  open: vi.fn(),
  leave: vi.fn(),
  load: vi.fn(),
  handlers: new Map<string, (event: { payload: unknown }) => void>(),
}));
vi.mock("../../services/tauri/claudeChat", () => ({
  openClaudeChat: calls.open,
  leaveClaudeChat: calls.leave,
  loadClaudeChat: calls.load,
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((name: string, handler: (event: { payload: unknown }) => void) => {
    calls.handlers.set(name, handler);
    return Promise.resolve(() => {
      if (calls.handlers.get(name) === handler) calls.handlers.delete(name);
    });
  }),
}));

import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeChatChanged, ClaudeChatPage } from "../../types/claudeChat";
import { followClaudeChat, loadOlderEntries, type ChatFollower } from "./followClaudeChat";
import { changed, page, text } from "./testing";

const chat = () => useAppStore.getState().claudeChats.s1;
const ids = () => chat()?.entries.map((e) => e.id);
const emit = (more: Partial<ClaudeChatChanged>) =>
  calls.handlers.get("claude-session-chat")?.({ payload: changed(more) });
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

function answerLater() {
  let answer: (page: ClaudeChatPage) => void = () => {};
  calls.open.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
  return (value: ClaudeChatPage) => answer(value);
}

let follower: ChatFollower;
beforeEach(() => {
  calls.handlers.clear();
  calls.open.mockReset().mockResolvedValue(page({ entries: [text("a")] }));
  calls.leave.mockReset().mockResolvedValue(undefined);
  calls.load.mockReset();
  useAppStore.setState({ claudeChats: {}, claudePlaces: {} });
});

// One that goes on would share its registration with the next test.
afterEach(async () => {
  follower?.stop();
  await settled();
});

describe("followClaudeChat", () => {
  it("shows the page and then each change", async () => {
    follower = followClaudeChat("s1");
    await settled();
    emit({ upserts: [text("b")] });
    emit({ chat_session_id: "other", seq: 12, upserts: [text("x")] });
    expect(ids()).toEqual(["a", "b"]);
    expect(chat()?.status).toBe("ready");
  });

  it("keeps the changes that come while the page is on its way", async () => {
    const answer = answerLater();
    follower = followClaudeChat("s1");
    await settled();
    emit({ upserts: [text("b")] });
    answer(page({ entries: [text("a")] }));
    await settled();
    expect(ids()).toEqual(["a", "b"]);
    expect(calls.open).toHaveBeenCalledTimes(1);
  });

  it("skips the changes the page already has, and takes the later ones", async () => {
    const answer = answerLater();
    follower = followClaudeChat("s1");
    await settled();
    emit({ seq: 10, upserts: [text("a", "old")] });
    emit({ seq: 11, upserts: [text("b")] });
    answer(page({ entries: [text("a")] }));
    await settled();
    expect(chat()?.entries).toEqual([text("a"), text("b")]);
  });

  it("gets the new conversation when its first change says nothing else", async () => {
    follower = followClaudeChat("s1");
    await settled();
    calls.open.mockResolvedValue(page({ epoch: 2, seq: 0, entries: [text("n")] }));
    emit({ epoch: 2, seq: 1 });
    await settled();
    expect(ids()).toEqual(["n"]);
  });

  it("opens again after a gap, another conversation or lost events", async () => {
    follower = followClaudeChat("s1");
    await settled();
    emit({ seq: 14 });
    await settled();
    emit({ epoch: 2, seq: 1 });
    await settled();
    expect(calls.open).toHaveBeenCalledTimes(3);
    calls.handlers.get("remote-events-lost")?.({ payload: { connection_id: "elsewhere" } });
    await settled();
    expect(calls.open).toHaveBeenCalledTimes(3);
  });

  it("tells a machine without the chat from one that failed", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    calls.open.mockRejectedValueOnce("Unknown method: open_claude_chat");
    follower = followClaudeChat("s1");
    await settled();
    expect(chat()?.status).toBe("missing");
    calls.open.mockRejectedValueOnce("disk full");
    follower.reopen();
    await settled();
    expect(chat()?.status).toBe("failed");
    follower.reopen();
    await settled();
    expect(chat()?.status).toBe("ready");
  });

  const openingOf = (call: number): unknown => calls.open.mock.calls[call]?.[2];

  it("leaves the open it belongs to, without waiting for it", async () => {
    follower = followClaudeChat("s1");
    await settled();
    calls.leave.mockReturnValueOnce(new Promise(() => {}));
    follower.stop();
    expect(calls.leave).toHaveBeenCalledWith("s1", openingOf(0));
    follower = followClaudeChat("s1");
    await settled();
    expect(calls.open).toHaveBeenCalledTimes(2);
    expect(openingOf(1)).not.toBe(openingOf(0));
  });

  it("leaves at once and again when an open is answered after the stop", async () => {
    const answer = answerLater();
    follower = followClaudeChat("s1");
    await settled();
    follower.stop();
    expect(calls.leave.mock.calls).toEqual([["s1", openingOf(0)]]);
    answer(page());
    await settled();
    expect(calls.leave.mock.calls).toEqual([["s1", openingOf(0)], ["s1", openingOf(0)]]);
  });

  it.each([
    ["first", "second"],
    ["second", "first"],
  ])("goes on when a session is opened again before it answered: %s, %s", async (...order) => {
    const answers = { first: answerLater(), second: answerLater() };
    const first = followClaudeChat("s1");
    await settled();
    first.stop();
    follower = followClaudeChat("s1");
    await settled();
    for (const name of order) {
      answers[name as "first" | "second"](page({ entries: [text("a")] }));
      await settled();
    }
    expect(calls.leave.mock.calls).toEqual([["s1", openingOf(0)]]);
    emit({ upserts: [text("b")] });
    expect(ids()).toEqual(["a", "b"]);
  });

  it("leaves the open that still runs when the next one failed", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    follower = followClaudeChat("s1");
    await settled();
    calls.open.mockRejectedValueOnce("offline");
    follower.reopen();
    await settled();
    follower.stop();
    expect(calls.leave).toHaveBeenCalledWith("s1", openingOf(0));
  });
});

describe("loadOlderEntries", () => {
  it("asks once for what comes before the first entry", async () => {
    calls.open.mockResolvedValue(page({ entries: [text("b")], has_more: true }));
    follower = followClaudeChat("s1");
    await settled();
    calls.load.mockResolvedValue({ entries: [text("a")], has_more: false });
    await Promise.all([loadOlderEntries("s1"), loadOlderEntries("s1")]);
    expect(calls.load).toHaveBeenCalledTimes(1);
    expect(calls.load).toHaveBeenCalledWith("s1", 1, "b", 80);
    expect(ids()).toEqual(["a", "b"]);
    await loadOlderEntries("s1");
    expect(calls.load).toHaveBeenCalledTimes(1);
  });

  it("begins with the new end when the conversation has changed", async () => {
    calls.open.mockResolvedValue(page({ entries: [text("b")], has_more: true }));
    follower = followClaudeChat("s1");
    await settled();
    calls.load.mockResolvedValue({ entries: [text("a")], has_more: true });
    await loadOlderEntries("s1");
    calls.load.mockRejectedValue("CHAT_CHANGED");
    await loadOlderEntries("s1");
    await settled();
    expect(calls.open).toHaveBeenCalledTimes(2);
    expect(ids()).toEqual(["b"]);
    expect(chat()?.status).toBe("ready");
  });

  it("says when it failed for another reason", async () => {
    calls.open.mockResolvedValue(page({ entries: [text("b")], has_more: true }));
    follower = followClaudeChat("s1");
    await settled();
    calls.load.mockRejectedValue("offline");
    await expect(loadOlderEntries("s1")).rejects.toBe("offline");
    expect(calls.open).toHaveBeenCalledTimes(1);
  });
});

describe("leaving and coming back", () => {
  const entries = (from: number, to: number) =>
    Array.from({ length: to - from }, (_, i) => text(`e${from + i}`));

  it("shows what was said meanwhile, no gap and nothing twice", async () => {
    calls.open.mockResolvedValue(page({ entries: entries(0, 300) }));
    followClaudeChat("s1").stop();
    follower = followClaudeChat("s1");
    await settled();
    useAppStore.getState().updateClaudePlace("s1", { turn: { id: "e50", top: 0 }, newest: "e299" });
    follower.stop();
    expect(ids()).toContain("e50");
    emit({ upserts: [text("lost")] });
    calls.open.mockResolvedValue(page({ entries: entries(200, 420), seq: 200 }));
    follower = followClaudeChat("s1");
    // What was there shows before the page comes.
    expect(ids()).toContain("e50");
    await settled();
    expect(calls.open.mock.lastCall?.[1]).toBe(500);
    const now = ids()!;
    expect(now.slice(now.indexOf("e50"))).toEqual(entries(50, 420).map((e) => e.id));
    follower.stop();
  });

  it("keeps the chats that were left last, and nothing of those only passed", async () => {
    for (let i = 0; i < 25; i++) {
      follower = followClaudeChat(`s${i}`);
      await settled();
      follower.stop();
    }
    followClaudeChat("passed").stop();
    const kept = Object.keys(useAppStore.getState().claudeChats);
    expect(kept).toHaveLength(10);
    expect(kept[0]).toBe("s15");
  });
});
