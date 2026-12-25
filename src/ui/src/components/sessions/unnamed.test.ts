import { beforeEach, describe, expect, it } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import type { LiveClaudeSession } from "../../types/claudeSession";
import type { Workspace } from "../../types/workspace";
import { sessionNameIn } from "./sessionName";
import { unnamedName } from "./unnamed";

const at = (hours: number, minutes: number) => {
  const day = new Date();
  day.setHours(hours, minutes, 0, 0);
  return day.toISOString();
};
const ws = (id: string, project: string, over: Partial<Workspace> = {}) =>
  ({
    id,
    repository_id: project,
    name: "wobbly-columbine",
    branch_name: "me/wobbly-columbine",
    status: "Active",
    created_at: at(9, 1),
    ...over,
  }) as Workspace;
const chat = (id: string, workspace_id: string, created_at: string, name = "New chat") =>
  ({ id, workspace_id, created_at, name, status: "Active" }) as ChatSession;

describe("a session without a name", () => {
  const s = {
    // As of another machine: its own project and folder ids, the same shape.
    workspaces: [ws("a", "p1"), ws("b", "p1", { remote_connection_id: "c1" }), ws("c", "p2")],
    sessionsByWorkspace: {
      a: [chat("a1", "a", at(14, 5)), chat("a2", "a", at(14, 5)), chat("a3", "a", at(14, 7))],
      b: [chat("b1", "b", at(14, 5))],
      c: [chat("c1", "c", at(14, 5)), chat("c2", "c", at(14, 5), "Fix login")],
    },
    claudeFirstPrompts: { a3: "  Tìm đơn\nhàng bị lệch " },
  };
  const names = (state: typeof s) =>
    Object.fromEntries(
      Object.entries(state.sessionsByWorkspace).flatMap(([id, list]) =>
        list.map((c) => [c.id, sessionNameIn(state, id, c.id)]),
      ),
    );

  it("is called by its first message, else by when it was opened, numbered where that is the same", () => {
    const all = names(s);
    expect(all.a1).toMatch(/^New session .*05/);
    expect(all.a2).toBe(`${all.a1} (2)`);
    expect(all.b1).toBe(`${all.a1} (3)`);
    // Another project stands under its own header.
    expect(all.c1).toBe(all.a1);
    expect(all.a3).toBe("Tìm đơn hàng bị lệch");
    expect(all.c2).toBe("Fix login");
  });

  it("cuts a long message and knows a session only by its id", () => {
    const state = { ...s, claudeFirstPrompts: { x: "one two three four five six seven eight nine ten eleven" } };
    expect(unnamedName(state, "x")).toBe("one two three four five six seven eight nine ten…");
    expect(sessionNameIn(state, "b", "x")).toMatch(/^one two/);
    expect(sessionNameIn(state, "b", "unknown")).toMatch(/^New session .*01/);
    expect(unnamedName(s, "unknown")).toBe("New session");
  });
});

describe("the name of a session while people write in it", () => {
  const host = (id: string, over: Partial<LiveClaudeSession> = {}) =>
    ({ chat_session_id: id, workspace_id: "a", pty_id: 7, state: "running", shared: true, ...over }) as LiveClaudeSession;
  const by = (name: string, preview: string) => ({ id: 1, at_ms: 1, name, role: "", preview });
  const store = () => useAppStore.getState();
  const say = (id: string, name: string, preview: string, over: Partial<LiveClaudeSession> = {}) => {
    store().applyClaudeSessionChanged(host(id, { ...over, last_prompt: by(name, preview) }));
    return sessionNameIn(store(), "a", id);
  };

  beforeEach(() =>
    useAppStore.setState({
      workspaces: [ws("a", "p1")],
      sessionsByWorkspace: { a: [chat("a1", "a", at(14, 5))] },
      claudeSessions: {},
      claudeSessionEnds: {},
      claudeSessionLastExit: {},
      claudeFirstPrompts: {},
    }),
  );

  it("stays the lead's own name, whoever writes, also before its row is listed", () => {
    const lead = { ...chat("lead", "a", at(14, 5)), is_lead: true, claude_name: "Lead 2" };
    for (const listed of [[], [lead]]) {
      useAppStore.setState({ sessionsByWorkspace: { a: listed } });
      const over = { is_lead: true, claude_name: "Lead 2" };
      expect(say("lead", "Mai", "Lưu dữ liệu ở đâu?", over)).toBe("Lead 2");
      expect(say("lead", "Nam", "Dùng Postgres, vì nhiều người ghi cùng lúc.", over)).toBe("Lead 2");
    }
  });

  it("puts a person's name, then Claude's title, before what the lead calls it", () => {
    const child = { ...chat("kid", "a", at(14, 5)), claude_name: "Analysis" };
    const called = (over: Partial<ChatSession>) => {
      useAppStore.setState({ sessionsByWorkspace: { a: [{ ...child, ...over }] } });
      return sessionNameIn(store(), "a", "kid");
    };
    expect(called({ name: "Of Mai", name_edited: true })).toBe("Of Mai");
    expect(called({ name: "Compare the orders" })).toBe("Compare the orders");
    expect(called({})).toBe("Analysis");
  });

  it("is no name that Claude made up for the other sessions", () => {
    const parent = { ...chat("p", "a", at(14, 5)), claude_name: "app-3f" };
    useAppStore.setState({ sessionsByWorkspace: { a: [parent] } });
    const over = { claude_name: "app-3f" };
    expect(say("p", "Mai", "Chia việc cho ba phiên", over)).toBe("Chia việc cho ba phiên");
  });

  it("stays the first message after the second, and after Claude started again", () => {
    expect(say("a1", "Mai", "/model opus")).toMatch(/^New session/);
    expect(say("a1", "Mai", "Tìm đơn hàng bị lệch")).toBe("Tìm đơn hàng bị lệch");
    expect(say("a1", "Nam", "Dùng Postgres")).toBe("Tìm đơn hàng bị lệch");
    store().endClaudeSession("a1", { kind: "exited", code: 0 });
    expect(sessionNameIn(store(), "a", "a1")).toBe("Tìm đơn hàng bị lệch");
    store().replaceClaudeSessions(null, [host("a1", { last_prompt: by("Nam", "Chạy lại") })]);
    expect(sessionNameIn(store(), "a", "a1")).toBe("Tìm đơn hàng bị lệch");
  });

  it("takes the first message from a host that tells it", () => {
    expect(say("a1", "Nam", "Dùng Postgres")).toBe("Dùng Postgres");
    const first_prompt = by("Mai", "Tìm đơn hàng bị lệch");
    expect(say("a1", "Nam", "Chạy lại", { first_prompt })).toBe("Tìm đơn hàng bị lệch");
  });
});
