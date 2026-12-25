import { describe, expect, it } from "vitest";
import type { Activity } from "../../types/claudeActivity";
import {
  personKey,
  rowsByDay,
  wantedEntries,
  withEntry,
  withNewestPage,
  withOlderPage,
  type ActivityLog,
} from "./activityLog";

const DAY = 86_400_000;
const NOON = new Date(2026, 11, 24, 12, 5).getTime();

function entry(n: number, over: Partial<Activity> = {}): Activity {
  return {
    id: String(n),
    chat_session_id: "s1",
    session_name: "Lead",
    at_ms: NOON + n * 1000,
    who: { name: "Mai", role: "BA", color: 0, from_host: false },
    kind: "message",
    text: `text ${n}`,
    detail: null,
    prompt_id: null,
    ...over,
  };
}
const run = (from: number, to: number) =>
  Array.from({ length: to - from + 1 }, (_, i) => entry(from + i));
const ids = (log: ActivityLog | null) => log?.entries.map((e) => Number(e.id));

describe("the loaded history", () => {
  it("keeps older pages while the newest still connects to them", () => {
    const first = withNewestPage(null, { entries: run(5, 6), more: true });
    const older = withOlderPage(first, "5", { entries: run(3, 4), more: true });
    const grown = withNewestPage(older, { entries: run(6, 7), more: true });
    expect(ids(grown)).toEqual([3, 4, 5, 6, 7]);
    expect(grown.hasOlder).toBe(true);
    // More arrived than one page holds: what lies between isn't known.
    const jumped = withNewestPage(grown, { entries: run(20, 21), more: true });
    expect(ids(jumped)).toEqual([20, 21]);
    // An older page that was asked for before the jump has no place any more.
    expect(withOlderPage(jumped, "3", { entries: run(1, 2), more: false })).toBe(jumped);
  });

  it("puts an entry at its time, once, and leaves out what belongs to a page not loaded", () => {
    const log: ActivityLog = { entries: run(5, 7), hasOlder: true };
    expect(ids(withEntry(log, entry(8)))).toEqual([5, 6, 7, 8]);
    expect(ids(withEntry(log, entry(9, { at_ms: entry(6).at_ms })))).toEqual([5, 6, 9, 7]);
    expect(ids(withEntry(log, entry(6, { text: "again" })))).toEqual([5, 6, 7]);
    expect(withEntry(log, entry(1))).toBe(log);
    expect(ids(withEntry({ ...log, hasOlder: false }, entry(1)))).toEqual([1, 5, 6, 7]);
  });

  it("starts a new day where the date changes", () => {
    const rows = rowsByDay([entry(1, { at_ms: NOON - DAY }), entry(2), entry(3)]);
    expect(rows.map((r) => r.type)).toEqual(["day", "entry", "entry", "day", "entry"]);
    expect(rows.flatMap((r) => (r.type === "entry" ? r.key : []))).toEqual(["3", "2", "1"]);
  });
});

describe("what is wanted", () => {
  const entries = [
    entry(1),
    entry(2, { kind: "answer", text: "Giữ lại", detail: "Xoá bảng cũ?" }),
    entry(3, { kind: "allowed", text: "Bash: npm test", who: null }),
    entry(4, {
      kind: "tag",
      who: { name: "Claude", role: "", from_host: false },
      detail: "Lan, Hung",
    }),
    entry(5, { kind: "from_a_newer_host" }),
  ];
  const find = (over: Partial<Parameters<typeof wantedEntries>[1]>) =>
    wantedEntries(entries, { filter: "all", person: null, query: "", ...over }, (e) =>
      e.who ? `${e.who.name} - ${e.who.role}` : "Unknown",
    ).map((e) => Number(e.id));

  it("is everything, the messages, or the decisions", () => {
    expect(find({})).toEqual([1, 2, 3, 4, 5]);
    expect(find({ filter: "messages" })).toEqual([1, 4]);
    expect(find({ filter: "decisions" })).toEqual([2, 3]);
  });

  it("is what one person did, or nobody known", () => {
    expect(find({ person: personKey(entry(1)) })).toEqual([1, 2, 5]);
    expect(find({ person: "" })).toEqual([3]);
  });

  it("is also where that person was asked, whatever their role", () => {
    expect(find({ person: "Lan\n" })).toEqual([4]);
    expect(find({ person: "Hung\nDev" })).toEqual([4]);
    expect(find({ person: "Ho\n" })).toEqual([]);
  });

  it("finds words in the text, the question and the name, without accents", () => {
    expect(find({ query: "giu lai" })).toEqual([2]);
    expect(find({ query: "bang cu" })).toEqual([2]);
    expect(find({ query: "unknown" })).toEqual([3]);
    expect(find({ query: "mai - ba", filter: "decisions" })).toEqual([2]);
  });
});
