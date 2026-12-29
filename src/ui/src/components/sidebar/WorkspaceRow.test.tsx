// @vitest-environment happy-dom

import { Profiler, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("react-i18next", async (importOriginal) => ({
  ...(await importOriginal<typeof import("react-i18next")>()),
  useTranslation: () => ({ t: (key: string) => key }),
}));

import { useAppStore } from "../../stores/useAppStore";
import type { Workspace } from "../../types/workspace";
import type { ChatSession } from "../../types/chat";
import { makeEntry } from "../claude-session/testing";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { WorkspaceRow, type WorkspaceRowActions } from "./WorkspaceRow";
import { formatElapsedCompact } from "../../utils/format";
import { repoAttention, workspaceRowBadge } from "./workspaceRowState";

function makeWorkspace(id: string, overrides: Partial<Workspace> = {}): Workspace {
  return {
    id,
    repository_id: "r1",
    name: `ws-${id}`,
    branch_name: `branch-${id}`,
    worktree_path: null,
    status: "Active",
    agent_status: "Idle",
    status_line: "",
    created_at: "2026-01-01T00:00:00Z",
    sort_order: 0,
    input_values: null,
    remote_connection_id: null,
    ...overrides,
  };
}

function makeSession(id: string, wsId: string, overrides: Partial<ChatSession> = {}): ChatSession {
  return {
    id,
    workspace_id: wsId,
    session_id: null,
    name: `session-${id}`,
    name_edited: false,
    turn_count: 0,
    sort_order: 0,
    status: "Active",
    created_at: "2026-01-01T00:00:00Z",
    archived_at: null,
    cli_invocation: null,
    agent_status: "Idle",
    needs_attention: false,
    attention_kind: null,
    ...overrides,
  };
}

const actions: WorkspaceRowActions = { onPointer: vi.fn(), justDragged: () => false };

function row(id: string, renders: Record<string, number>, selected = false): ReactNode {
  return (
    <Profiler
      key={id}
      id={id}
      onRender={() => {
        renders[id] = (renders[id] ?? 0) + 1;
      }}
    >
      <WorkspaceRow
        workspaceId={id}
        selected={selected}
        dragEnabled={false}
        isDragging={false}
        dropPlacement={null}
        actions={actions}
      />
    </Profiler>
  );
}

describe("workspaceRowBadge", () => {
  it("ranks a question above a plan above an unread completion", () => {
    const plan = { needs_attention: true, attention_kind: "Plan" as const };
    const ask = { needs_attention: true, attention_kind: "Ask" as const };
    expect(workspaceRowBadge([plan, ask], true, "Idle")).toBe("ask");
    expect(workspaceRowBadge([plan], true, "Idle")).toBe("plan");
    expect(workspaceRowBadge([], true, "Idle")).toBe("done");
    expect(workspaceRowBadge(undefined, false, "Idle")).toBeNull();
  });

  it("holds an unread completion back while the agent is still busy", () => {
    expect(workspaceRowBadge([], true, "Running")).toBeNull();
    expect(workspaceRowBadge([], true, "Compacting")).toBeNull();
  });
});

describe("repoAttention", () => {
  it("counts active workspaces that need you and flags a pending question", () => {
    const workspaces = [
      makeWorkspace("a"),
      makeWorkspace("b"),
      makeWorkspace("c", { status: "Archived" }),
      makeWorkspace("d", { repository_id: "r2" }),
    ];
    const sessions = {
      a: [makeSession("sa", "a", { needs_attention: true, attention_kind: "Plan" })],
      c: [makeSession("sc", "c", { needs_attention: true, attention_kind: "Ask" })],
      d: [makeSession("sd", "d", { needs_attention: true, attention_kind: "Ask" })],
    };
    expect(repoAttention("r1", workspaces, sessions, new Set(["b"]))).toEqual({ count: 2, ask: false });
    expect(repoAttention("r2", workspaces, sessions, new Set())).toEqual({ count: 1, ask: true });
    // Holding the unread badge while background agents work also holds the repo count.
    const sessionsWithB = { ...sessions, b: [makeSession("sb", "b")] };
    expect(
      repoAttention("r1", workspaces, sessionsWithB, new Set(["b"]), { sb: ["toolu_1"] }),
    ).toEqual({ count: 1, ask: false });
  });
});

describe("formatElapsedCompact", () => {
  it("stays compact", () => {
    expect(formatElapsedCompact(22)).toBe("22s");
    expect(formatElapsedCompact(4 * 60 + 12)).toBe("4m");
    expect(formatElapsedCompact(65 * 60)).toBe("1h 5m");
  });
});

describe("WorkspaceRow", () => {
  beforeEach(() => {
    useAppStore.setState({
      workspaces: [makeWorkspace("a"), makeWorkspace("b")],
      sessionsByWorkspace: {
        a: [makeSession("sa", "a", { name: "Fix the cart" })],
        b: [makeSession("sb", "b", { name: "New chat" })],
      },
      unreadCompletions: new Set<string>(),
      scmSummary: {},
      scmDetails: {},
      workspaceEnvironment: {},
      workspaceTerminalCommands: {},
      completedTurns: {},
      sidebarShowPrTag: true,
      sidebarShowBranch: true,
      liveAgentTasks: {},
    });
  });

  afterEach(cleanupUi);

  it("hides the PR tag and the branch when row display turns them off", async () => {
    useAppStore.setState({
      workspaces: [makeWorkspace("a", { branch_name: "dev/ws-a" })],
      scmSummary: { a: { hasPr: true, prState: "open", ciState: null, lastUpdated: 0 } },
    });
    const renders: Record<string, number> = {};
    const { container } = await renderUi(<>{row("a", renders)}</>);
    expect(container.querySelector("[data-pr-state]")).not.toBeNull();
    expect(container.querySelector('[class*="wsBranch"]')?.textContent).toBe("dev/ws-a");

    await actUi(() => useAppStore.setState({ sidebarShowPrTag: false, sidebarShowBranch: false }));
    expect(container.querySelector("[data-pr-state]")).toBeNull();
    expect(container.textContent).not.toContain("ws-a");
    expect(container.textContent).toContain("Fix the cart");
  });

  it("is one line: the branch and the folder's name are in the tooltip", async () => {
    useAppStore.setState({ sidebarShowBranch: false });
    const { container } = await renderUi(<>{row("a", {})}</>);
    const name = container.querySelector<HTMLElement>('[class*="wsName"]');
    expect(name?.textContent).toBe("Fix the cart");
    expect(name?.title.split("\n")).toEqual(["Fix the cart", "ws-a", "branch-a"]);
    expect(container.textContent).not.toContain("branch-a");
  });

  it("re-renders only the row whose workspace status changed", async () => {
    const renders: Record<string, number> = {};
    const { container } = await renderUi(<>{[row("a", renders), row("b", renders)]}</>);
    expect(container.textContent).toContain("Fix the cart");
    expect(container.textContent).toContain("ws-b");
    const before = { ...renders };

    // Workspace a starts running: a new workspaces array where only a's
    // object changes, as the workspaces slice produces.
    await actUi(() =>
      useAppStore.setState((s) => ({
        workspaces: s.workspaces.map((w) =>
          w.id === "a" ? { ...w, agent_status: "Running" } : w,
        ),
      })),
    );
    expect(renders.a).toBeGreaterThan(before.a);
    expect(renders.b).toBe(before.b);

    // Then a asks a question: only a's sessions change.
    const afterRun = { ...renders };
    await actUi(() =>
      useAppStore.setState((s) => ({
        sessionsByWorkspace: {
          ...s.sessionsByWorkspace,
          a: [makeSession("sa", "a", { needs_attention: true, attention_kind: "Ask" })],
        },
      })),
    );
    expect(renders.a).toBeGreaterThan(afterRun.a);
    expect(renders.b).toBe(afterRun.b);
  });

  it("draws the dot of the row's state", async () => {
    useAppStore.setState((s) => ({
      workspaces: s.workspaces.map((w) =>
        w.id === "b" ? { ...w, agent_status: "Running" } : w,
      ),
      sessionsByWorkspace: {
        ...s.sessionsByWorkspace,
        a: [makeSession("sa", "a", { needs_attention: true, attention_kind: "Ask" })],
      },
    }));
    const renders: Record<string, number> = {};
    const { container } = await renderUi(<>{[row("a", renders), row("b", renders)]}</>);
    const states = Array.from(container.querySelectorAll("[data-sign]")).map((el) =>
      el.getAttribute("data-sign"),
    );
    expect(states).toEqual(["needs-you", "running"]);
  });

  it("has no dot when nothing happens, and shows the PR as a neutral tag", async () => {
    useAppStore.setState((s) => ({
      workspaces: s.workspaces.map((w) =>
        w.id === "a" ? { ...w, agent_status: "Stopped" } : w,
      ),
      scmSummary: {
        a: { hasPr: true, prState: "open", ciState: "failure", lastUpdated: 0 },
        b: { hasPr: true, prState: "merged", ciState: null, lastUpdated: 0 },
      },
      scmDetails: {
        a: {
          workspace_id: "a",
          pull_request: {
            number: 1062,
            title: "t",
            state: "open",
            url: "",
            author: "",
            branch: "",
            base: "",
            draft: false,
            ci_status: "failure",
          },
          ci_checks: [],
          provider: null,
          error: null,
        },
      },
    }));
    const renders: Record<string, number> = {};
    const { container } = await renderUi(<>{[row("a", renders), row("b", renders)]}</>);
    expect(container.querySelector("[data-sign]")).toBeNull();
    const tags = Array.from(container.querySelectorAll("[data-pr-state]"));
    expect(tags.map((el) => el.querySelector("[data-icon]")?.getAttribute("data-icon"))).toEqual([
      "pull-request",
      "merge",
    ]);
    expect(tags[0].textContent).toBe(`#${1062}`);
    expect(tags[0].hasAttribute("data-failing")).toBe(true);
    expect(tags[0].getAttribute("title")).toBe("PR: open, CI: failure");
    // No detail yet for b: the glyph shows alone.
    expect(tags[1].textContent).toBe("");
    expect(tags[1].hasAttribute("data-failing")).toBe(false);
  });

  it("keeps the dot of the session that is on screen", async () => {
    const entry = (over: object) => ({
      a1: makeEntry({ chat_session_id: "a1", workspace_id: "a", state: "running", waiting: null, ...over }),
    });
    useAppStore.setState({
      selectedWorkspaceId: "a",
      selectedSessionIdByWorkspaceId: { a: "a1" },
      sessionsByWorkspace: { a: [makeSession("a1", "a")] },
      claudeSessions: entry({}),
    });
    const renders: Record<string, number> = {};
    const { container } = await renderUi(<>{row("a", renders, true)}</>);
    const sign = () => container.querySelector("[data-sign]")?.getAttribute("data-sign") ?? null;
    expect(container.querySelector('[aria-selected="true"]')).not.toBeNull();
    expect(sign()).toBe("running");

    const waiting = { reason: "done", detail: null, since_ms: 5 } as const;
    const over = { state: "idle", waiting } as const;
    await actUi(() =>
      useAppStore.setState({
        claudeSeenDone: { a1: 5 },
        claudeSessions: entry({ ...over, in_background: { helpers: 0, commands: 2 } }),
      }),
    );
    expect(sign()).toBe("background");
    await actUi(() => useAppStore.setState({ claudeSessions: entry(over) }));
    await vi.waitFor(() => expect(sign()).toBeNull());
  });

  it("has no dot while a workspace sleeps", async () => {
    useAppStore.setState((s) => ({
      workspaces: s.workspaces.map((w) => (w.id === "a" ? { ...w, sleeping: true } : w)),
    }));
    const renders: Record<string, number> = {};
    const { container } = await renderUi(<>{row("a", renders)}</>);
    expect(container.querySelector("[data-sign]")).toBeNull();
    expect(container.querySelector('[class*="wsSleeping"]')).not.toBeNull();
  });

  it("reads busy while background agents work after the parent's turn ended", async () => {
    useAppStore.setState({ liveAgentTasks: { sa: ["toolu_1"] }, unreadCompletions: new Set(["a"]) });
    const renders: Record<string, number> = {};
    const { container } = await renderUi(<>{row("a", renders)}</>);
    expect(container.querySelector('[data-sign="running"]')).not.toBeNull();
    expect(container.querySelector('[data-sign="done"]')).toBeNull();

    await actUi(() => useAppStore.setState({ liveAgentTasks: {} }));
    expect(container.querySelector('[data-sign="done"]')).not.toBeNull();
  });

  it("shows no PR tag on an archived workspace", async () => {
    useAppStore.setState((s) => ({
      workspaces: s.workspaces.map((w) => (w.id === "a" ? { ...w, status: "Archived" } : w)),
      scmSummary: { a: { hasPr: true, prState: "open", ciState: null, lastUpdated: 0 } },
    }));
    const renders: Record<string, number> = {};
    const { container } = await renderUi(<>{row("a", renders)}</>);
    expect(container.querySelector("[data-pr-state]")).toBeNull();
    expect(container.querySelector('[data-icon="archive"]')).not.toBeNull();
  });

  it("does not re-render for streamed changes to other workspaces' turns", async () => {
    const renders: Record<string, number> = {};
    await renderUi(<>{[row("a", renders), row("b", renders)]}</>);
    const before = { ...renders };
    await actUi(() =>
      useAppStore.setState({
        completedTurns: { other: [] },
        workspaceTerminalCommands: { other: { 1: "make dev" } },
      }),
    );
    expect(renders).toEqual(before);
  });
});
