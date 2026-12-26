import { describe, expect, it } from "vitest";
import { shortened, shownChat, takeEvent, takeOlder, takePage } from "./chatState";
import { changed, page, prompt, text, tool } from "./testing";

const ids = (chat: { entries: { id: string }[] }) => chat.entries.map((e) => e.id);
const open = (more = {}) => takePage(undefined, page(more), []).chat;

describe("takeEvent", () => {
  it("adds new entries and replaces the ones it knows, in place", () => {
    const before = open({ entries: [prompt("p"), tool("t", "Bash", {}, { status: "running" }), text("a")] });
    const { chat, again } = takeEvent(
      before,
      changed({ upserts: [tool("t", "Bash", {}, { status: "done" }), text("b")] }),
    );
    expect(again).toBe(false);
    expect(ids(chat)).toEqual(["p", "t", "a", "b"]);
    expect(chat.entries[1]).toMatchObject({ status: "done" });
    expect(chat.entries[0]).toBe(before.entries[0]);
  });

  it("takes the live text, the question and the model as they are now", () => {
    const { chat } = takeEvent(
      open({ live: { message_id: "m", text: "Hel" }, model: "opus" }),
      changed({ live: null, model: "sonnet", effort: "high" }),
    );
    expect(chat).toMatchObject({ live: null, model: "sonnet", effort: "high", seq: 11 });
  });

  it("adds what is new to the live text", () => {
    const before = open({ live: { message_id: "m", text: "Hi 👋 " } });
    const grown = changed({ live: { message_id: "m", after: 6, text: "Mai" } });
    const { chat } = takeEvent(before, grown);
    expect(chat.live).toEqual({ message_id: "m", text: "Hi 👋 Mai" });
    const nothing = { message_id: "m", after: 9, text: "" };
    const later = takeEvent(chat, changed({ seq: 12, model: "opus", live: nothing })).chat;
    expect(later.live).toBe(chat.live);
    // All of it, as from an older machine or after its beginning was written.
    const rest = { message_id: "m", text: "Mai" };
    expect(takeEvent(later, changed({ seq: 13, live: rest })).chat.live).toEqual(rest);
  });

  it("asks again when something was added to a text it doesn't have", () => {
    const added = { message_id: "m", after: 3, text: "lo" };
    for (const live of [null, { message_id: "m", text: "He" }, { message_id: "m1", text: "Hel" }]) {
      const before = open({ live });
      expect(takeEvent(before, changed({ live: added }))).toEqual({ chat: before, again: true });
    }
  });

  it("ignores an event the page already contained", () => {
    const before = open();
    expect(takeEvent(before, changed({ seq: 10, upserts: [text("x")] }))).toEqual({
      chat: before,
      again: false,
    });
  });

  it("asks again after a gap or for another conversation", () => {
    expect(takeEvent(open(), changed({ seq: 13 })).again).toBe(true);
    expect(takeEvent(open(), changed({ epoch: 2, seq: 1 })).again).toBe(true);
  });
});

describe("shownChat", () => {
  const live = (words: string, message_id = "m") => ({ message_id, text: words });

  it("stays the same while only the live text grows", () => {
    const before = open({ entries: [prompt("p")], live: live("Hel") });
    const shown = shownChat(null, before);
    const { chat } = takeEvent(before, changed({ live: live("Hello") }));
    expect(chat.live?.text).toBe("Hello");
    expect(shownChat(shown, chat)).toBe(shown);
  });

  it("is new for an entry, another live text and its end", () => {
    const before = open({ live: live("Hel") });
    const shown = shownChat(null, before);
    for (const change of [
      { live: live("Hel"), upserts: [text("a")] },
      { live: live("Hel", "m2") },
      { live: null },
      { live: live("Hel"), model: "opus" },
    ]) {
      const { chat } = takeEvent(before, changed(change));
      expect(shownChat(shown, chat)).toBe(chat);
    }
  });
});

describe("takePage", () => {
  it("keeps what it knows, so that going back to a session draws only what is new", () => {
    const say = (more = {}) => page({ entries: [prompt("p"), text("a")], ...more });
    const before = takePage(undefined, say(), []).chat;
    const back = takePage(before, structuredClone(say({ seq: 12 })), []).chat;
    expect(back.entries).toBe(before.entries);
    expect(back.queued).toBe(before.queued);

    const more = takePage(before, structuredClone(say({ entries: [text("a"), text("b")] })), []).chat;
    expect(ids(more)).toEqual(["p", "a", "b"]);
    expect(more.entries[1]).toBe(before.entries[1]);
    const other = takePage(before, structuredClone(say({ epoch: 9 })), []).chat;
    expect(other.entries).not.toBe(before.entries);
  });

  it("applies the events that arrived before the page", () => {
    const { chat, again } = takePage(undefined, page({ entries: [prompt("p")] }), [
      changed({ seq: 10, upserts: [text("old")] }),
      changed({ seq: 11, upserts: [text("a")] }),
      changed({ seq: 12, upserts: [text("b")] }),
    ]);
    expect(again).toBe(false);
    expect(ids(chat)).toEqual(["p", "a", "b"]);
  });

  it("asks again when one of those is missing, but not for an older conversation", () => {
    expect(takePage(undefined, page(), [changed({ seq: 12 })]).again).toBe(true);
    expect(takePage(undefined, page({ epoch: 3 }), [changed({ epoch: 2, seq: 99 })]).again).toBe(false);
  });

  it("keeps older entries that were loaded, when it joins them", () => {
    const before = takeOlder(open({ entries: [text("c"), text("d")], has_more: true }), 1, {
      entries: [text("a"), text("b")],
      has_more: false,
    });
    const { chat } = takePage(before, page({ seq: 20, entries: [text("d"), text("e")], has_more: true }), []);
    expect(ids(chat)).toEqual(["a", "b", "c", "d", "e"]);
    expect(chat.hasMore).toBe(false);
  });

  it("starts over for a new conversation, and when entries in between are missing", () => {
    const before = open({ entries: [text("a")] });
    expect(ids(takePage(before, page({ epoch: 2, entries: [text("z")] }), []).chat)).toEqual(["z"]);
    const { chat } = takePage(before, page({ entries: [text("y")], has_more: true }), []);
    expect(ids(chat)).toEqual(["y"]);
    expect(chat.hasMore).toBe(true);
  });
});

describe("takeOlder", () => {
  it("puts them first, without doubles", () => {
    const chat = takeOlder(open({ entries: [text("b")], has_more: true }), 1, {
      entries: [text("a"), text("b")],
      has_more: true,
    });
    expect(ids(chat)).toEqual(["a", "b"]);
    expect(chat.hasMore).toBe(true);
  });

  it("ignores an answer about another conversation and stops at an empty one", () => {
    const before = open({ has_more: true });
    expect(takeOlder(before, 7, { entries: [text("a")], has_more: true })).toBe(before);
    expect(takeOlder(before, 1, { entries: [], has_more: true }).hasMore).toBe(false);
  });
});

it("shortens a conversation that left the screen", () => {
  const chat = open({ entries: [text("a"), text("b"), text("c")] });
  expect(shortened(chat, 3)).toBe(chat);
  expect(shortened(chat, 2)).toMatchObject({ hasMore: true, entries: [{ id: "b" }, { id: "c" }] });
});
