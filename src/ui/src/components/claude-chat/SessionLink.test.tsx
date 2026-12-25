// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it } from "vitest";
import { useAppStore, type AppState } from "../../stores/useAppStore";
import type { ChatSession } from "../../types/chat";
import { makeWorkspace } from "../sidebar/sidebarTreeFixtures";
import { cleanupUi, renderUi } from "../ui/test-render";
import { SessionLink } from "./SessionLink";
import { ChatSurfaceContext, type ChatSurface } from "./chatSurface";

const session = (id: string, name: string, claude_name?: string) =>
  ({ id, workspace_id: "w1", name, name_edited: true, status: "Active", claude_name }) as ChatSession;
const surface: ChatSurface = {
  sessionId: "lead",
  worktreePath: null,
  hold: () => {},
  openFile: undefined,
  resolveFilePath: undefined,
  nameOf: () => null,
};

async function leadsTo(name: string, id?: string, shown = name): Promise<string | null> {
  useAppStore.setState({ selectedWorkspaceId: null, selectedSessionIdByWorkspaceId: {} });
  const { container } = await renderUi(
    <ChatSurfaceContext.Provider value={surface}>
      <SessionLink name={name} id={id} />
    </ChatSurfaceContext.Provider>,
  );
  expect(container.textContent).toBe(shown);
  container.querySelector("button")?.click();
  await cleanupUi();
  return useAppStore.getState().selectedSessionIdByWorkspaceId.w1 ?? null;
}

beforeEach(() => {
  useAppStore.setState({
    workspaces: [makeWorkspace("w1")],
    sessionsByWorkspace: {
      w1: [
        session("lead", "Lead", "Lead"),
        session("old", "Analysis", "Refunds"),
        session("one", "Read the refund rules", "Analysis"),
        session("two", "Analysis 2", "Analysis 2"),
        session("plain", "Design"),
      ],
    },
  });
});
afterEach(cleanupUi);

it("goes to the session that Claude knows by the name, not to one with it as its title", async () => {
  expect(await leadsTo("Analysis")).toBe("one");
  expect(await leadsTo("Analysis 2")).toBe("two");
});

it("goes by the id when there is one, and by the title when no name is known", async () => {
  expect(await leadsTo("Analysis", "old")).toBe("old");
  expect(await leadsTo("Design")).toBe("plain");
});

it("says what a session is called when Claude made its name up", async () => {
  // It opened another session after it was listed here.
  useAppStore.setState({
    claudeSessions: { plain: { claude_name: "app-3f" } } as unknown as AppState["claudeSessions"],
  });
  expect(await leadsTo("app-3f", undefined, "Design")).toBe("plain");
  useAppStore.setState({ claudeSessions: {} });
});

it("is only a name when nothing has it", async () => {
  expect(await leadsTo("Tests")).toBeNull();
});
