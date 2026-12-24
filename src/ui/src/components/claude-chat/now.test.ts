import { describe, expect, it } from "vitest";
import i18n from "../../i18n";
import { nowOf, runningText, stepText, tasksOf } from "./now";
import { prompt, text, tool } from "./testing";
import { groupTurns } from "./turns";

const t = i18n.getFixedT("en", "chat");
const running = (id: string, name: string, input = {}) =>
  tool(id, name, input, { status: "running", duration_ms: null });

describe("stepText", () => {
  it("takes Claude's own words for a command", () => {
    expect(stepText(t, { name: "Bash", title: "Bash: rm -r x", about: "Removing\nthe toolchain" })).toBe(
      "Removing the toolchain",
    );
  });

  it("names the file or the command", () => {
    expect(stepText(t, { name: "Edit", title: "Edit: /a/b/hub.rs" })).toBe("Editing hub.rs");
    expect(stepText(t, { name: "Read", title: "Read: C:\\a\\hub.rs" })).toBe("Reading hub.rs");
    expect(stepText(t, { name: "Bash", title: "Bash: npm test" })).toBe("Running npm test");
    expect(stepText(t, { name: "Grep", title: "Grep: idempotency" })).toBe("Searching the code");
    expect(stepText(t, { name: "mcp__figma__get_file", title: "x" })).toBe("Using get_file");
    expect(stepText(t, null)).toBe("Working");
  });

  it("does without a name", () => {
    expect(stepText(t, { name: "Edit", title: "Edit" })).toBe("Editing a file");
    expect(stepText(t, { name: "Bash", title: "Bash" })).toBe("Running a command");
  });
});

describe("runningText", () => {
  it("counts what is alike", () => {
    const reads = ["1", "2", "3"].map((id) => running(id, "Read"));
    expect(runningText(t, reads)).toEqual({ text: "Reading 3 files", more: 0 });
  });

  it("tells the newest and how many more", () => {
    const steps = [
      running("1", "Read"),
      running("2", "Grep"),
      running("3", "Bash", { command: "x", description: "Build the app" }),
    ];
    expect(runningText(t, steps)).toEqual({ text: "Build the app", more: 2 });
  });
});

describe("nowOf", () => {
  const [turn] = groupTurns([
    prompt("p", "Go"),
    tool("1", "Read"),
    text("a", "First"),
    tool("2", "Edit"),
    running("3", "Bash"),
  ]);

  it("opens to the steps after the last text", () => {
    const now = nowOf(turn, false);
    expect(now.steps.map((e) => e.id)).toEqual(["2", "3"]);
    expect(now.running.map((e) => e.id)).toEqual(["3"]);
    expect(now.since).toBe(turn.entries[4].at_ms);
  });

  it("leaves them above the words that come in", () => {
    expect(nowOf(turn, true).steps.map((e) => e.id)).toEqual(["3"]);
  });

  it("counts from the end of the last step when none runs", () => {
    const [done] = groupTurns([prompt("p", "Go"), tool("1", "Read", {}, { duration_ms: 500 })]);
    expect(nowOf(done, false).since).toBe(done.entries[1].at_ms + 500);
    expect(nowOf(undefined, false)).toEqual({ running: [], steps: [], since: null });
  });
});

describe("tasksOf", () => {
  const todo = (id: string, ...states: string[]) =>
    tool(id, "TodoWrite", {
      todos: states.map((status, i) => ({ content: `Task ${i}`, status, activeForm: `Task ${i}` })),
    });

  it("keeps an open list from an earlier turn, and drops a finished one", () => {
    const open = groupTurns([prompt("p", "Go"), todo("1", "completed", "pending"), prompt("q", "On")]);
    expect(tasksOf(open)?.tasks).toHaveLength(2);
    const over = groupTurns([prompt("p", "Go"), todo("1", "completed"), prompt("q", "On")]);
    expect(tasksOf(over)).toBeNull();
    expect(tasksOf(over.slice(0, 1))?.tasks).toHaveLength(1);
    expect(tasksOf([])).toBeNull();
  });
});
