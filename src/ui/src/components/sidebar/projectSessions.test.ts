import { describe, expect, it } from "vitest";
import type { ChatSession } from "../../types/chat";
import { projectSessions } from "./projectSessions";
import { makeWorkspace } from "./sidebarTreeFixtures";

const session = (id: string, over: Partial<ChatSession> = {}) =>
  ({ id, status: "Active", agent_status: "Idle", ...over }) as ChatSession;

describe("projectSessions", () => {
  it("counts the nested ones, a row not loaded yet, and who works", () => {
    const workspaces = [
      makeWorkspace("a", { repository_id: "r" }),
      makeWorkspace("b", { repository_id: "r", agent_status: "Running" }),
      makeWorkspace("old", { repository_id: "r", status: "Archived" }),
      makeWorkspace("other", { repository_id: "q" }),
    ];
    const sessionsByWorkspace = {
      a: [session("1"), session("2", { agent_status: "Running" }), session("3", { status: "Archived" })],
    };
    expect(projectSessions({ workspaces, sessionsByWorkspace }, "r")).toEqual({ open: 3, running: 2 });
    expect(projectSessions({ workspaces, sessionsByWorkspace }, "none")).toEqual({ open: 0, running: 0 });
  });
});
