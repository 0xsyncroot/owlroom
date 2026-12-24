import { describe, expect, it } from "vitest";
import { note, peer, prompt, task, text, thinking, tool } from "./testing";
import type { ClaudeChatEntry } from "../../types/claudeChat";
import { answeredQuestions, groupTurns, turnGrouper, type Turn } from "./turns";

const shape = (turn: Turn) =>
  turn.blocks.map((b) => (b.type === "work" ? `work:${b.entries.map((e) => e.id).join("+")}` : `${b.type}:${b.id}`));

describe("groupTurns", () => {
  it("gives none for an empty conversation", () => {
    expect(groupTurns([])).toEqual([]);
  });

  it("starts a turn with each prompt and folds what Claude does between two texts", () => {
    const turns = groupTurns([
      prompt("p1"),
      thinking("h"),
      tool("t1", "Bash"),
      tool("t2", "Edit"),
      text("a"),
      tool("t3", "Read"),
      prompt("p2"),
      text("b"),
    ]);
    expect(turns.map((t) => t.prompt?.id)).toEqual(["p1", "p2"]);
    expect(shape(turns[0])).toEqual(["work:h+t1+t2", "text:a", "work:t3"]);
  });

  it("starts a turn with what another session wrote", () => {
    const turns = groupTurns([prompt("p"), text("a"), peer("q"), tool("t", "Bash"), text("b")]);
    expect(turns.map(shape)).toEqual([["text:a"], ["work:q+t", "text:b"]]);
  });

  it("takes messages and ended background tasks that came together as one turn", () => {
    const turns = groupTurns([text("a"), peer("q1"), task("d"), peer("q2"), text("b"), task("e"), text("c")]);
    expect(turns.map(shape)).toEqual([["text:a"], ["work:q1+d+q2", "text:b"], ["work:e", "text:c"]]);
  });

  it("shows entries of a turn whose prompt is not loaded yet", () => {
    const [turn] = groupTurns([text("a"), prompt("p")]);
    expect(turn.prompt).toBeNull();
    expect(shape(turn)).toEqual(["text:a"]);
  });

  it("keeps the time of a turn, not its end note, and shows the other notes", () => {
    const [turn] = groupTurns([
      prompt("p"),
      text("a"),
      note("i", { note: "interrupted" }),
      note("e", { duration_ms: 66_000 }),
    ]);
    expect(turn.durationMs).toBe(66_000);
    expect(shape(turn)).toEqual(["text:a", "note:i"]);
  });

  it("keeps one card of tasks for a turn, with the newest state", () => {
    const todo = (id: string, first: string) =>
      tool(id, "TodoWrite", {
        todos: [
          { content: "Read the code", status: first },
          { content: "Fix it", status: "pending" },
        ],
      });
    const [turn] = groupTurns([prompt("p"), todo("t1", "in_progress"), text("a"), todo("t2", "completed")]);
    expect(shape(turn)).toEqual(["tasks:t1", "text:a"]);
    expect(turn.blocks[0]).toMatchObject({
      tasks: [
        { description: "Read the code", status: "completed" },
        { description: "Fix it", status: "pending" },
      ],
    });
  });

  it("follows tasks made one by one into later turns, and begins again after the last", () => {
    const create = (id: string, n: number) =>
      tool(id, "TaskCreate", { subject: `Task ${n}` }, { result: `Task #${n} created successfully` });
    const update = (id: string, taskId: string, status: string) => tool(id, "TaskUpdate", { taskId, status });
    const turns = groupTurns([
      prompt("p1"),
      create("c1", 1),
      create("c2", 2),
      update("u1", "1", "completed"),
      prompt("p2"),
      update("u2", "2", "completed"),
      prompt("p3"),
      create("c3", 3),
    ]);
    const states = turns.map((t) => t.blocks.flatMap((b) => (b.type === "tasks" ? b.tasks.map((x) => x.status) : [])));
    expect(states).toEqual([["completed", "pending"], ["completed", "completed"], ["pending"]]);
  });

  it("gives the same object for a turn that didn't change", () => {
    const entries = [prompt("p1"), tool("t", "TodoWrite", { todos: [{ content: "x", status: "pending" }] }), prompt("p2")];
    const before = groupTurns(entries);
    const after = groupTurns([...entries, text("a")], before);
    expect(after[0]).toBe(before[0]);
    expect(after[1]).not.toBe(before[1]);
  });
});

describe("answeredQuestions", () => {
  const input = { questions: [{ question: "Which one?" }, { question: 'And "then"?' }] };
  const ask = (result: string, more = {}) =>
    tool("t", "AskUserQuestion", input, { result, ...more });

  it("reads each answer from Claude's sentence", () => {
    const result =
      'Your questions have been answered: "Which one?"="A, B", "And "then"?"="My "own" words". You can now continue.';
    expect(answeredQuestions(ask(result))).toEqual([
      { question: "Which one?", answer: "A, B" },
      { question: 'And "then"?', answer: 'My "own" words' },
    ]);
  });

  it("gives none when the sentence is another one or nobody answered", () => {
    expect(answeredQuestions(ask("The user declined."))).toEqual([]);
    expect(answeredQuestions(ask("", { status: "failed" }))).toEqual([]);
  });
});

describe("turnGrouper", () => {
  const created = (id: string, subject: string) =>
    tool(id, "TaskCreate", { subject }, { result: `Task #${id.slice(1)} created successfully: ${subject}` });
  const updated = (id: string, taskId: string, status: string) => tool(id, "TaskUpdate", { taskId, status });
  const all: ClaudeChatEntry[] = [
    text("early"),
    prompt("p1"),
    created("c1", "One"),
    text("a"),
    prompt("p2"),
    created("c2", "Two"),
    updated("u1", "1", "completed"),
    text("b"),
    tool("r", "Bash", {}, { status: "running" }),
    peer("q"),
    peer("q2"),
    task("d"),
    updated("u2", "2", "completed"),
    text("c"),
  ];

  it("gives the same as grouping everything, at every step", () => {
    const group = turnGrouper();
    for (let end = 0; end <= all.length; end++) {
      expect(group(all.slice(0, end))).toEqual(groupTurns(all.slice(0, end)));
    }
    // One in the middle ends, older ones come, the newest ones go.
    const done = all.map((e) => (e.id === "r" ? tool("r", "Bash", {}, { status: "done" }) : e));
    const older = [prompt("p0"), created("c0", "Zero"), ...done];
    for (const entries of [done, older, older.slice(0, 6), older.slice(0, 13), []]) {
      expect(group(entries)).toEqual(groupTurns(entries));
    }
  });

  it("keeps the turns and blocks that didn't change", () => {
    const group = turnGrouper();
    const before = group(all.slice(0, 8));
    const after = group([...all.slice(0, 8), text("more")]);
    expect(after.slice(0, 2)).toEqual(before.slice(0, 2));
    expect(after[0]).toBe(before[0]);
    expect(after[1]).toBe(before[1]);
    expect(after[2]).not.toBe(before[2]);
    before[2].blocks.forEach((block, i) => expect(after[2].blocks[i]).toBe(block));
  });
});
