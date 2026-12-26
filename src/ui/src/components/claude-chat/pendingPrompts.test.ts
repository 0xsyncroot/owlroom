import { describe, expect, it } from "vitest";
import type { StoredAttachment } from "../../types/chat";
import { onTheWay, stillPending } from "./pendingPrompts";
import { prompt, text } from "./testing";

const file: StoredAttachment = {
  id: "f",
  filename: "a.png",
  media_type: "image/png",
  data_base64: "AA==",
  size_bytes: 1,
  text_content: null,
};
const sent = (id: string, body: string, after: string | null = "a") => ({ id, text: body, after });

describe("stillPending", () => {
  it("keeps a message until Claude's record has it", () => {
    const pending = [sent("1", "run  the\ntests")];
    expect(stillPending(pending, [text("a")]).left).toBe(pending);
    expect(stillPending(pending, [text("a"), prompt("p", "run the tests\n[file.txt]")]).left).toEqual([]);
  });

  it("does not take an old message of the same text for it", () => {
    const pending = [sent("1", "go on")];
    expect(stillPending(pending, [prompt("p", "go on"), text("a")]).left).toBe(pending);
  });

  it("needs one entry for each of two equal messages", () => {
    const pending = [sent("1", "go on"), sent("2", "go on")];
    expect(stillPending(pending, [text("a"), prompt("p", "go on")]).left).toEqual([pending[1]]);
  });

  it("drops what was sent to a conversation that is over", () => {
    expect(stillPending([sent("1", "hello")], [text("other")]).left).toEqual([]);
  });

  it("knows files without words by the message that has some", () => {
    const pending = [{ ...sent("1", ""), files: [file] }];
    expect(stillPending(pending, [text("a"), prompt("p", "something else")]).left).toBe(pending);
    const withPicture = prompt("q", "", { images: 1 });
    expect(stillPending(pending, [text("a"), prompt("p", "else"), withPicture])).toEqual({
      left: [],
      arrived: [[pending[0], withPicture]],
    });
  });
});

describe("onTheWay", () => {
  const sent = (text: string) => ({ id: text, text, after: null });
  it("shows a message once that waits in Claude's queue as well", () => {
    const queued = [{ text: "Fix  it", from: null }, { text: "Fix it", from: "Lead" }];
    expect(onTheWay([sent("Fix it"), sent("Then test")], queued)).toEqual([
      { ...queued[0], inQueue: true, own: true, asQueued: "Fix  it", pendingId: "Fix it" },
      { ...queued[1], inQueue: true, asQueued: "Fix it" },
      { text: "Then test", from: null, inQueue: false, own: true },
    ]);
  });
  it("keeps the files and the words of what Claude has in its queue", () => {
    const queued = [{ text: "/tmp/a.png Look at this", from: null }];
    expect(onTheWay([{ ...sent("Look at this"), files: [file] }], queued)).toEqual([
      {
        text: "Look at this",
        from: null,
        files: [file],
        inQueue: true,
        own: true,
        asQueued: queued[0].text,
        pendingId: "Look at this",
      },
    ]);
  });
  it("shows two equal messages twice", () => {
    expect(onTheWay([sent("go"), sent("go")], [{ text: "go", from: null }])).toHaveLength(2);
  });

  const from = (by: string, body: string) => ({
    by,
    text: body,
    images: 0,
    files: [],
    sender: { name: by, role: null, color: null },
  });
  it("shows what others send, in the order in which it came", () => {
    const coming = [from("Mai", "go"), from("me", "go"), from("Binh", "Look at this")];
    const shown = onTheWay([{ ...sent("go"), files: [file] }], [], coming, "me");
    expect(shown.map(({ by, text: body, files }) => [by, body, files])).toEqual([
      ["Mai", "go", undefined],
      [undefined, "go", [file]],
      ["Binh", "Look at this", undefined],
    ]);
  });
  it("keeps the whole text of a long message of this window", () => {
    const long = "word ".repeat(300);
    const [shown, ...more] = onTheWay([sent(long)], [], [from("me", `${long.slice(0, 1000)}…`)], "me");
    expect(more).toEqual([]);
    expect(shown).toEqual({ text: long, from: null, inQueue: false, own: true, pendingId: long });
  });
  it("knows why the machine keeps a message, and how the machine calls it", () => {
    const long = "word ".repeat(300);
    const cut = `${long.slice(0, 1000)}…`;
    const [shown] = onTheWay([sent(long)], [], [{ ...from("me", cut), held: "typing" }], "me");
    expect(shown).toMatchObject({ text: long, own: true, held: "typing", asQueued: cut });
  });
  it("knows this person's own, also from the terminal", () => {
    const queued = [{ text: "typed", from: null, by: "me", sender: from("me", "").sender }];
    const shown = onTheWay([], queued, [from("me", "sent"), from("Mai", "hers")], "me");
    expect(shown.map(({ text: body, own }) => [body, own])).toEqual([
      ["typed", true],
      ["sent", true],
      ["hers", undefined],
    ]);
  });
  it("does not take somebody else's words for the ones of this window", () => {
    expect(onTheWay([sent("go")], [{ text: "go", from: null, by: "Mai" }], [], "me")).toHaveLength(2);
    // Without a name for this window there is only the text.
    expect(onTheWay([sent("go")], [], [from("Mai", "go")])).toHaveLength(1);
  });
});
