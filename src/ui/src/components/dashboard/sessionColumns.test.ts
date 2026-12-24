import { describe, expect, it } from "vitest";
import { columnsOf, costByRow, gridTemplate } from "./sessionColumns";
import type { SessionRow } from "./sessionRows";

const row = (id: string, over: Partial<SessionRow> = {}) =>
  ({ id, sessionId: id, workspaceId: `w-${id}`, branch: "", people: "", sinceMs: null, ...over }) as SessionRow;

type Store = Parameters<typeof columnsOf>[1];
const store = (over: Record<string, unknown> = {}) =>
  ({
    claudeSessions: {},
    lastMessages: {},
    toolActivities: {},
    workspaceMetrics: {},
    scmSummary: {},
    ...over,
  }) as unknown as Store;

describe("columnsOf", () => {
  const plain = { repo: false, cost: false };

  it("leaves out what no row has", () => {
    expect(columnsOf([row("a")], store(), plain)).toBe("state,name,menu");
    expect(columnsOf([row("a"), row("b", { branch: "main", sinceMs: 5 })], store(), plain)).toBe(
      "state,name,where,time,menu",
    );
  });

  it("shows a column as soon as one row has something for it", () => {
    const s = store({
      claudeSessions: { b: { step: { name: "Bash", title: "Bash: ls", at_ms: 1, more: 0 } } },
      workspaceMetrics: { "w-a": { additions: 3, deletions: 0 } },
      scmSummary: { "w-b": { hasPr: true } },
    });
    const rows = [row("a", { people: "Mai" }), row("b")];
    expect(columnsOf(rows, s, { repo: true, cost: true })).toBe(
      "state,name,activity,company,where,changes,pr,cost,menu",
    );
  });

  it("gives a narrow list neither the changes nor the pull request", () => {
    const wide = gridTemplate("state,name,changes,pr,menu").match(/minmax\([^)]*\)|\S+/g);
    expect(wide).toHaveLength(5);
    expect(gridTemplate("state,name,changes,pr,menu", true).match(/minmax\([^)]*\)|\S+/g)).toHaveLength(3);
  });

  it("gives a machine's name room, but not in a narrow list", () => {
    expect(gridTemplate("name,company", false, true)).toContain("minmax(150px");
    expect(gridTemplate("name,company", true, true)).toBe(gridTemplate("name,company", true));
  });
});

describe("costByRow", () => {
  it("tells the cost of a folder once, beside its main session", () => {
    const rows = [
      row("a1", { workspaceId: "a" }),
      row("a2", { workspaceId: "a", main: true }),
      row("b1", { workspaceId: "b" }),
      row("b2", { workspaceId: "b" }),
      row("c1", { workspaceId: "c" }),
    ];
    expect([...costByRow(rows, { a: 2, b: 1, c: 0 })]).toEqual([
      ["a2", 2],
      ["b1", 1],
    ]);
    expect(costByRow(rows, null).size).toBe(0);
  });
});
