import { describe, expect, it } from "vitest";
import type { ClaudeSessionEntry, ClaudeWaiting } from "../../types/claudeSession";
import { subagentSessionKey } from "../../types/subagent";
import {
  buildSessionRows,
  countSessions,
  filterRows,
  groupRows,
  groupWithWaiting,
  keepPlaces,
  placesOf,
  rowSign,
  reuseRows,
  type SessionRow,
  type SessionRowsInput,
} from "./sessionRows";

const T0 = 1_800_000_000_000;

type Ws = SessionRowsInput["workspaces"][number];
type Session = NonNullable<SessionRowsInput["sessionsByWorkspace"][string]>[number];

function ws(id: string, over: Partial<Ws> = {}): Ws {
  return {
    id,
    name: `ws-${id}`,
    branch_name: `me/ws-${id}`,
    repository_id: "r1",
    status: "Active",
    agent_status: "Idle",
    remote_connection_id: null,
    ...over,
  };
}

function session(id: string, over: Partial<Session> = {}): Session {
  return {
    id,
    name: `chat ${id}`,
    name_edited: false,
    status: "Active",
    agent_status: "Idle",
    needs_attention: false,
    attention_kind: null,
    ...over,
  };
}

function claude(id: string, workspaceId: string, over: Partial<ClaudeSessionEntry> = {}): ClaudeSessionEntry {
  return {
    chat_session_id: id,
    workspace_id: workspaceId,
    pty_id: 1,
    state: "idle",
    shared: false,
    cols: 80,
    rows: 24,
    viewers: [{ id: "local", name: "Me", role: "" }],
    typing: [],
    last_send: null,
    waiting: null,
    state_since_ms: T0,
    started_at_ms: T0,
    connectionId: null,
    ...over,
  } as ClaudeSessionEntry;
}

const waits = (reason: ClaudeWaiting["reason"], since_ms: number, detail: string | null = null) => ({
  waiting: { reason, detail, since_ms },
});

function input(over: Partial<SessionRowsInput> = {}): SessionRowsInput {
  return {
    workspaces: [],
    repoName: (id) => `repo-${id}`,
    machineName: (id) => `machine-${id}`,
    sessionsByWorkspace: {},
    selectedSessionIds: {},
    claudeSessions: {},
    claudeSessionEnds: {},
    claudeTagged: {},
    claudeSeenDone: {},
    me: null,
    ownViewerId: (entry) => (entry.connectionId === null ? "local" : "me"),
    agentQuestions: {},
    agentApprovals: {},
    planApprovals: {},
    subagentControls: {},
    hasLiveAgents: () => false,
    unreadCompletions: new Set(),
    promptStartTime: {},
    finishedAt: {},
    ...over,
  };
}

const states = (rows: readonly SessionRow[]) => rows.map((r) => `${r.id}:${r.state}`);

describe("buildSessionRows", () => {
  it("puts Claude's and other agents' sessions in one list, whoever waits first", () => {
    const rows = buildSessionRows(
      input({
        workspaces: [ws("a"), ws("b"), ws("c", { agent_status: "Running" }), ws("d"), ws("e")],
        sessionsByWorkspace: {
          a: [session("a1"), session("a2")],
          b: [session("b1")],
          c: [session("c1", { agent_status: "Running" })],
          d: [session("d1", { agent_status: "Stopped" })],
          e: [session("e1")],
        },
        claudeSessions: {
          a1: claude("a1", "a", { state: "running", state_since_ms: T0 + 5 }),
          a2: claude("a2", "a", waits("done", T0 + 9)),
          e1: claude("e1", "e"),
        },
        agentQuestions: { b1: { questions: [{ question: "Which colour?" }] } },
        promptStartTime: { c: T0 + 7 },
      }),
    );
    expect(states(rows)).toEqual([
      "b1:needs-you",
      "c1:running",
      "a1:running",
      "a2:done",
      "e1:idle",
      "d1:idle",
    ]);
    // Stopping an agent is no error.
    expect(rows.find((r) => r.id === "d1")?.stopped).toBe(true);
    expect(rows[0].need).toEqual({ reason: "question", detail: "Which colour?" });
    expect(rows.map((r) => r.claude)).toEqual([false, false, true, true, true, false]);
  });

  it("lists the newest first within a state, an unknown time after the known ones", () => {
    const rows = buildSessionRows(
      input({
        workspaces: [ws("a"), ws("b"), ws("c")],
        sessionsByWorkspace: { c: [session("c1")] },
        claudeSessions: {
          late: claude("late", "a", waits("confirm", T0 + 100, "Bash: npm test")),
          early: claude("early", "b", waits("plan", T0)),
        },
        planApprovals: { c1: { planContent: "# Move the table\n\n1. Copy" } },
      }),
    );
    expect(rows.map((r) => r.id)).toEqual(["late", "early", "c1"]);
    expect(rows[0].need).toEqual({ reason: "confirm", detail: "Bash: npm test" });
    expect(rows[2]).toMatchObject({ need: { reason: "plan", detail: "Move the table" }, sinceMs: null });
  });

  it("says what another agent's approval is for, and catches its sub-agents'", () => {
    const rows = buildSessionRows(
      input({
        workspaces: [ws("a", { remote_connection_id: "m1" })],
        sessionsByWorkspace: { a: [session("cmd"), session("file"), session("child"), session("flag")] },
        agentApprovals: {
          cmd: { kind: "commandExecution", details: [{ labelKey: "command", value: "cargo test\n--all" }] },
          file: { kind: "fileChange", details: [{ labelKey: "path", value: "src/a.ts" }] },
        },
        subagentControls: {
          [subagentSessionKey("m1", "child")]: [{}],
          // Resolved: the empty list stays behind.
          [subagentSessionKey("m1", "flag")]: [],
        },
      }),
    );
    expect(Object.fromEntries(rows.map((r) => [r.id, r.need]))).toEqual({
      cmd: { reason: "confirm", detail: "Bash: cargo test" },
      file: { reason: "confirm", detail: "Edit: src/a.ts" },
      child: { reason: "confirm", detail: null },
    });
  });

  it("names the other people and the machine, never this window", () => {
    const viewers = [
      { id: "local", name: "Lan", role: "" },
      { id: "me", name: "Minh", role: "" },
      { id: "x", name: "An", role: "BA" },
    ];
    const rows = buildSessionRows(
      input({
        workspaces: [ws("here"), ws("there", { remote_connection_id: "m1" })],
        claudeSessions: {
          h: claude("h", "here", { shared: true, viewers, last_send: { viewer: viewers[2], at_ms: T0 } }),
          t: claude("t", "there", {
            shared: true,
            viewers,
            connectionId: "m1",
            last_send: { viewer: viewers[1], at_ms: T0 },
          }),
        },
      }),
    );
    const byId = Object.fromEntries(rows.map((r) => [r.id, r]));
    expect(byId.h).toMatchObject({ people: "Minh, An", machine: null, lastSender: "An" });
    expect(byId.t).toMatchObject({ people: "Lan, An", machine: "machine-m1", lastSender: null });
  });

  it("knows the newest prompt, who wrote it, and whether that was this person", () => {
    const by = (name: string, role = "") => ({
      last_prompt: { id: 3, at_ms: T0, name, role, preview: "Sửa đường dẫn" },
    });
    const rows = buildSessionRows(
      input({
        workspaces: [ws("a")],
        me: { name: "Minh", role: "Dev" },
        claudeSessions: {
          // This window isn't among the viewers of a session nobody looks at.
          mine: claude("mine", "a", { ...by("Minh", "Dev"), viewers: [] }),
          // It joined under an earlier name.
          named: claude("named", "a", by("Me")),
          other: claude("other", "a", by("Mai", "BA")),
          nobody: claude("nobody", "a", by("")),
          none: claude("none", "a"),
        },
      }),
    );
    const said = Object.fromEntries(rows.map((r) => [r.id, [r.prompt, r.promptBy, r.promptIsMine]]));
    expect(said).toEqual({
      mine: ["Sửa đường dẫn", "Minh", true],
      named: ["Sửa đường dẫn", "Me", true],
      other: ["Sửa đường dẫn", "Mai", false],
      nobody: ["Sửa đường dẫn", "", false],
      none: ["", "", false],
    });
    const found = (query: string) => filterRows(rows, query, "all").map((r) => r.id);
    expect(found("duong dan").sort()).toEqual(["mine", "named", "nobody", "other"]);
    expect(found("mai")).toEqual(["other"]);
  });

  it("copes with what isn't known: no sessions loaded, no times, no name", () => {
    const rows = buildSessionRows(
      input({
        workspaces: [
          ws("busy", { agent_status: "Running" }),
          ws("broken", { agent_status: { Error: "spawn failed\ntrace" } }),
          ws("unread"),
          ws("quiet"),
        ],
        sessionsByWorkspace: { unread: [session("u1"), session("u2")] },
        selectedSessionIds: { unread: "u2" },
        claudeSessions: { orphan: claude("orphan", "gone") },
        unreadCompletions: new Set(["unread"]),
        finishedAt: { unread: T0 },
      }),
    );
    expect(states(rows)).toEqual(["busy:running", "u2:done", "broken:failed"]);
    expect(rows[0]).toMatchObject({ sessionId: null, name: "ws-busy", sinceMs: null });
    expect(rows[1].sinceMs).toBe(T0);
    expect(rows[2].problem).toBe("spawn failed");
  });

  it("calls a session what the sidebar calls it, never by a made-up folder name", () => {
    const made = { name: "wobbly-columbine", branch_name: "me/wobbly-columbine", agent_status: "Running" as const };
    const rows = buildSessionRows(
      input({
        workspaces: [ws("a", made), ws("b", { ...made, name: "payment-rework" })],
        sessionsByWorkspace: {
          a: [session("a1", { name: "New chat", agent_status: "Running" }), session("a2", { name: "Fix it", agent_status: "Running" })],
          b: [session("b1", { name: "New chat", agent_status: "Running" })],
        },
      }),
    );
    expect(rows.map((row) => `${row.id}:${row.name}`).sort()).toEqual([
      "a1:New session",
      "a2:Fix it",
      "b1:payment-rework",
    ]);
  });

  it("leaves out archived sessions and Claude sessions that ended", () => {
    const rows = buildSessionRows(
      input({
        workspaces: [ws("a")],
        sessionsByWorkspace: { a: [session("old", { status: "Archived", agent_status: "Running" })] },
        claudeSessions: { x: claude("x", "a", { state: "exited" }) },
      }),
    );
    expect(rows).toEqual([]);
  });

  it("does not add a second row for a workspace whose session already runs", () => {
    const rows = buildSessionRows(
      input({
        workspaces: [ws("a", { agent_status: "Running" })],
        sessionsByWorkspace: { a: [session("a1"), session("a2")] },
        claudeSessions: { a1: claude("a1", "a", { state: "running" }) },
      }),
    );
    expect(states(rows)).toEqual(["a1:running"]);
  });
});

function row(id: string, over: Partial<SessionRow> = {}): SessionRow {
  const [base] = buildSessionRows(
    input({ workspaces: [ws(id)], claudeSessions: { [id]: claude(id, id) } }),
  );
  return { ...base, ...over };
}

describe("rows without a name", () => {
  const unnamed = (id: string, created_at: string) => session(id, { name: "New chat", created_at });

  it("are told apart by their first message, else by when they were opened", () => {
    const at = new Date();
    at.setHours(14, 5, 0, 0);
    const opened = at.toISOString();
    const first = "Tìm đơn hàng bị lệch";
    const prompt = (preview: string) => ({ id: 1, at_ms: T0, name: "Mai", role: "", preview });
    const rows = buildSessionRows(
      input({
        workspaces: [ws("a", { name: "wobbly-columbine", branch_name: "me/wobbly-columbine" })],
        sessionsByWorkspace: { a: [unnamed("s1", opened), unnamed("s3", opened), unnamed("s2", opened), unnamed("s4", opened)] },
        claudeFirstPrompts: { s1: first, s4: first },
        claudeSessions: {
          s1: claude("s1", "a", { last_prompt: prompt(first) }),
          s2: claude("s2", "a"),
          s3: claude("s3", "a"),
          s4: claude("s4", "a", { last_prompt: prompt("Dùng Postgres") }),
        },
      }),
    );
    const byId = Object.fromEntries(rows.map((r) => [r.id, r]));
    expect(byId.s1).toMatchObject({ name: first, named: false, prompt: "" });
    // What was said last is what it does, not its name.
    expect(byId.s4).toMatchObject({ name: first, named: false, prompt: "Dùng Postgres" });
    // The first of that minute is s1: a number stays with its session.
    expect(byId.s2.name).toMatch(/^New session .*05.* \(2\)$/);
    expect(byId.s3.name).toBe(byId.s2.name.replace("(2)", "(3)"));
  });
});

describe("the sign of a row", () => {
  it("is red, yellow, purple, grey, blue, in this order, and nothing when idle or for who else is tagged", () => {
    const tag = { waiting_for: [{ name: "Mai", role: "BA" }] };
    const rows = buildSessionRows(
      input({
        workspaces: [ws("a")],
        claudeSessions: {
          failed: claude("failed", "a", { ...tag, ...waits("failed", T0) }),
          asks: claude("asks", "a", { ...tag, ...waits("question", T0) }),
          mai: claude("mai", "a", { ...tag, state: "running" }),
          me: claude("me", "a", waits("done", T0)),
          runs: claude("runs", "a", { state: "running" }),
          fresh: claude("fresh", "a", waits("done", T0)),
          seen: claude("seen", "a", waits("done", T0)),
          helped: claude("helped", "a", {
            ...waits("done", T0),
            in_background: { helpers: 1, commands: 1 },
          }),
          serves: claude("serves", "a", {
            ...waits("done", T0),
            in_background: { helpers: 0, commands: 1 },
          }),
        },
        claudeTagged: { me: "a" },
        claudeSeenDone: { seen: T0, helped: T0, serves: T0 },
      }),
    );
    expect(Object.fromEntries(rows.map((r) => [r.id, rowSign(r)]))).toEqual({
      failed: "failed",
      asks: "needs-you",
      mai: "running",
      me: "tagged",
      runs: "running",
      fresh: "done",
      seen: null,
      helped: "running",
      serves: "background",
    });
    // Whoever is tagged is needed there.
    expect(rows.filter((r) => r.state === "needs-you").map((r) => r.id).sort()).toEqual(["asks", "me"]);
    expect(rowSign(row("x", { state: "idle", stopped: true }))).toBeNull();
  });
});

describe("reuseRows", () => {
  it("keeps every object but the one that changed", () => {
    const need = { reason: "confirm", detail: "Bash: ls" } as const;
    const before = [row("a", { state: "needs-you", need }), row("b"), row("c")];
    const next = [row("a", { state: "needs-you", need: { ...need } }), row("b", { shared: true }), row("c")];
    const after = reuseRows(before, next);
    expect(after[0]).toBe(before[0]);
    expect(after[1]).toBe(next[1]);
    expect(after[2]).toBe(before[2]);
  });
});

describe("counts and filters", () => {
  const rows = [
    row("a", { state: "needs-you" }),
    row("b", { state: "running", name: "Fix login" }),
    row("c", { state: "done", open: false, repoName: "site" }),
    row("d", { state: "failed", open: false }),
    row("e", { state: "idle", machine: "Mac mini", branch: "chore/migration-41" }),
  ];

  it("counts open sessions apart from their state", () => {
    expect(countSessions(rows)).toEqual({ open: 3, "needs-you": 1, running: 1, done: 1, failed: 1 });
    expect(countSessions([])).toEqual({ open: 0, "needs-you": 0, running: 0, done: 0, failed: 0 });
  });

  it("each count's filter shows exactly that many rows", () => {
    const counts = countSessions(rows);
    for (const filter of ["open", "needs-you", "running", "done", "failed"] as const) {
      expect(filterRows(rows, "", filter)).toHaveLength(counts[filter]);
    }
    expect(filterRows(rows, "", "all")).toHaveLength(5);
  });

  it("searches session, project, branch and machine, case-insensitively", () => {
    const search = (query: string) => filterRows(rows, query, "all").map((r) => r.id);
    expect(search("LOGIN")).toEqual(["b"]);
    expect(search("site")).toEqual(["c"]);
    expect(search("migration")).toEqual(["e"]);
    expect(search("mac")).toEqual(["e"]);
    expect(search("  ")).toHaveLength(5);
  });
});

describe("groupRows", () => {
  const rows = [
    row("d", { state: "needs-you" }),
    row("b", { state: "running", repoId: "r2", repoName: "site", connectionId: "m1", machine: "Mac mini" }),
    row("c"),
    row("a"),
  ];

  it("groups by project in repo order, keeping the rows' order", () => {
    const groups = groupRows(rows, "project", ["r2", "r1"]);
    expect(groups.map((g) => g.key)).toEqual(["r2", "r1"]);
    expect(groups[1].title).toBe("repo-r1");
    expect(groups[1].rows.map((r) => r.id)).toEqual(["d", "c", "a"]);
    expect(groups[1].summary).toEqual([{ state: "needs-you", count: 1 }]);
  });

  it("groups by status in status order", () => {
    expect(groupRows([...rows].reverse(), "status", []).map((g) => g.key)).toEqual([
      "needs-you",
      "running",
      "idle",
    ]);
  });

  it("groups by machine, this one first", () => {
    const groups = groupRows(rows, "machine", []);
    expect(groups.map((g) => [g.key, g.title])).toEqual([
      ["", ""],
      ["m1", "Mac mini"],
    ]);
  });

  it("keeps one untitled group for none, and no group when empty", () => {
    expect(groupRows(rows, "none", []).map((g) => g.rows.length)).toEqual([4]);
    expect(groupRows([], "none", [])).toEqual([]);
  });
});

describe("rows under the pointer", () => {
  const ids = (groups: ReturnType<typeof groupRows>) => groups.map((g) => [g.key, ...g.rows.map((r) => r.id)]);

  it("puts whoever waits before every project", () => {
    const rows = [row("d", { state: "needs-you", repoId: "r2" }), row("a"), row("b", { repoId: "r2" })];
    expect(ids(groupWithWaiting(rows, "project", ["r1", "r2"]))).toEqual([
      ["needs-you", "d"],
      ["r1", "a"],
      ["r2", "b"],
    ]);
    expect(ids(groupWithWaiting(rows, "none", []))).toEqual([["all", "d", "a", "b"]]);
  });

  it("stay where they are while states change, sessions end and new ones come", () => {
    const before = [row("a", { state: "running" }), row("b"), row("c")];
    const places = placesOf(groupWithWaiting(before, "project", ["r1"]));
    const after = [row("c", { state: "needs-you" }), row("new", { state: "running" }), row("a")];
    const live = groupWithWaiting(after, "project", ["r1"]);
    expect(ids(live)).toEqual([["needs-you", "c"], ["r1", "new", "a"]]);
    const kept = keepPlaces(places, live, after);
    expect(ids(kept)).toEqual([["r1", "a", "c", "new"]]);
    // In place, but with its news.
    expect(kept[0].rows[1].state).toBe("needs-you");
  });

  it("keep a row that no longer matches the filter", () => {
    const running = [row("a", { state: "running" }), row("b", { state: "running" })];
    const places = placesOf(groupRows(running, "none", []));
    const all = [row("a", { state: "done" }), running[1]];
    expect(ids(keepPlaces(places, groupRows([running[1]], "none", []), all))).toEqual([["all", "a", "b"]]);
  });
});
