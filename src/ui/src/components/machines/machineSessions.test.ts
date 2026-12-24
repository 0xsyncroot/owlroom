import { describe, expect, it } from "vitest";
import type { ChatSession } from "../../types/chat";
import { makeEntry } from "../claude-session/testing";
import { makeWorkspace } from "../sidebar/sidebarTreeFixtures";
import { machineSummary, sharedWithMe } from "./machineSessions";

const session = (id: string, workspace_id: string) =>
  ({ id, workspace_id, status: "Active", agent_status: "Idle" }) as ChatSession;
type State = Parameters<typeof machineSummary>[0];

function state(over: Partial<State> = {}): State {
  return {
    workspaces: [
      makeWorkspace("here"),
      ...["a", "b", "c"].map((id) => ({ ...makeWorkspace(id), remote_connection_id: "m1" })),
    ],
    sessionsByWorkspace: {
      here: [session("s0", "here")],
      a: [session("s1", "a"), session("s2", "a")],
      b: [session("s3", "b")],
      c: [session("s4", "c")],
    },
    claudeSessions: {
      s1: makeEntry({
        chat_session_id: "s1",
        workspace_id: "a",
        connectionId: "m1",
        waiting: { reason: "question", detail: null, since_ms: 1 },
      }),
    },
    claudeSessionEnds: {},
    claudeTagged: {},
    claudeSeenDone: {},
    liveAgentTasks: {},
    subagentRuns: {},
    unreadCompletions: new Set(),
    selectedWorkspaceId: null,
    ...over,
  } as State;
}

describe("the sessions of a machine", () => {
  it("knows what has to do with this person", () => {
    expect([...sharedWithMe(state(), "m1")!]).toEqual(["a"]);
    const more = state({ selectedWorkspaceId: "b", claudeTagged: { s4: "c" } });
    expect([...sharedWithMe(more, "m1")!].sort()).toEqual(["a", "b", "c"]);
  });

  it("tells nothing apart on a machine that names no shared session", () => {
    expect(sharedWithMe(state({ claudeSessions: {} }), "m1")).toBeNull();
    expect(machineSummary(state({ claudeSessions: {} }), "m1").sessions).toBe(4);
  });

  it("counts what can be opened and what waits for the person", () => {
    expect(machineSummary(state(), "m1")).toMatchObject({
      sessions: 1,
      needYou: 1,
      needSign: "needs-you",
      signal: { sign: "needs-you" },
    });
    expect(machineSummary(state(), null)).toMatchObject({ sessions: 1, needYou: 0, signal: null });
  });

  it("tells a decision from a tag", () => {
    const tag = { claudeTagged: { s4: "c" } };
    expect(machineSummary(state(tag), "m1")).toMatchObject({ needYou: 2, needSign: "needs-you" });
    expect(machineSummary(state({ ...tag, claudeSessions: {} }), "m1")).toMatchObject({
      needYou: 1,
      needSign: "tagged",
    });
  });
});
