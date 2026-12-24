import { describe, expect, it } from "vitest";
import { groupSessions, sessionNameOrNull, sessionTitle } from "./sessionGroup";

const session = (id: string, over: Record<string, unknown> = {}) => ({
  id,
  name: `Session ${id}`,
  name_edited: false,
  status: "Active" as const,
  sort_order: 0,
  ...over,
});
const shape = (sessions: Parameters<typeof groupSessions>[0]) => {
  const { main, nested } = groupSessions(sessions);
  return [main?.id ?? null, nested.map((n) => `${n.depth}:${n.session.id}`).join(" ")];
};

describe("groupSessions", () => {
  it("has no nested ones for a single session", () => {
    expect(shape([session("a")])).toEqual(["a", ""]);
  });

  it("nests the others under the first", () => {
    expect(shape([session("a"), session("b"), session("c")])).toEqual(["a", "1:b 1:c"]);
  });

  it("moves the next one up when the main session is closed", () => {
    expect(shape([session("a", { status: "Archived" }), session("b"), session("c")])).toEqual(["b", "1:c"]);
  });

  it("takes the lead first, wherever it stands", () => {
    expect(
      shape([
        session("a"),
        session("lead", { is_lead: true }),
        session("b", { parent_session_id: "lead" }),
        session("c", { parent_session_id: "b" }),
      ]),
    ).toEqual(["lead", "1:a 1:b 2:c"]);
  });

  it("keeps a session whose parent is closed, unknown or its own child", () => {
    expect(shape([session("a"), session("b", { parent_session_id: "gone" })])).toEqual(["a", "1:b"]);
    expect(
      shape([
        session("a"),
        session("b", { parent_session_id: "c" }),
        session("c", { parent_session_id: "b" }),
      ]),
    ).toEqual(["a", "1:b 1:c"]);
    expect(shape([session("b", { parent_session_id: "b" })])).toEqual(["b", ""]);
  });

  it("has nothing without sessions, or before they are known", () => {
    expect(shape([])).toEqual([null, ""]);
    expect(shape(undefined)).toEqual([null, ""]);
  });
});

describe("the one name of a session", () => {
  const made = { name: "wobbly-columbine", branch_name: "mai/wobbly-columbine", status: "Active" as const };
  const untitled = session("a", { name: "New chat" });
  const name = (s: typeof untitled | null, ws: typeof made | null, main = "a") => sessionNameOrNull(s, ws, main);

  it("takes the session's title first", () => {
    expect(name(session("a", { name: "Fix the login page" }), { ...made, name: "payment-rework" })).toBe("Fix the login page");
    expect(name(session("a", { name: "Typed by me", name_edited: true }), made)).toBe("Typed by me");
  });

  it("never shows a made-up folder name", () => {
    expect(name(untitled, made)).toBeNull();
    expect(name(null, made)).toBeNull();
  });

  it("takes the name a person gave the folder, for its main session only", () => {
    expect(name(untitled, { ...made, name: "payment-rework" })).toBe("payment-rework");
    expect(name(untitled, { ...made, name: "checkout-redesign", branch_name: "mai/checkout-redesign" })).toBe("checkout-redesign");
    expect(name(session("b", { name: "New chat" }), { ...made, name: "payment-rework" })).toBeNull();
    // Renamed to something that looks made up is still a person's choice.
    expect(name(untitled, { ...made, name: "brave-rose" })).toBe("brave-rose");
  });

  it("keeps the folder's name on an archived row, whose sessions are closed", () => {
    expect(name(null, { ...made, status: "Archived" as never })).toBe("wobbly-columbine");
  });
});

describe("sessionTitle", () => {
  it("knows a name that a person really typed", () => {
    expect(sessionTitle({ name: "New chat", name_edited: false })).toBeNull();
    expect(sessionTitle({ name: "New chat", name_edited: true })).toBe("New chat");
    expect(sessionTitle({ name: "  ", name_edited: true })).toBeNull();
  });
});
