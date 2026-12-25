import { describe, expect, it } from "vitest";
import i18n from "../../i18n";
import { peer, task, thinking, tool } from "./testing";
import { countWork, singleLabel, workLabel } from "./workSummary";

const label = (...entries: Parameters<typeof countWork>[0]) =>
  workLabel(i18n.getFixedT("en", "chat"), "en", countWork(entries));

describe("workLabel", () => {
  it("tells what was done, one phrase for each kind", () => {
    expect(label(tool("1", "Bash"), tool("2", "Bash"), tool("3", "PowerShell"))).toBe("Ran 3 commands");
    expect(
      label(
        tool("1", "Bash"),
        tool("2", "Edit", { file_path: "a.ts" }),
        tool("3", "MultiEdit", { file_path: "b.ts" }),
        tool("4", "Edit", { file_path: "a.ts" }),
      ),
    ).toBe("Edited 2 files, ran a command");
    expect(label(tool("1", "Read", { file_path: "a" }), tool("2", "Grep"), tool("3", "mcp__x__y"))).toBe(
      "Read a file, searched the code, used a tool",
    );
  });

  it("counts a file that was made and then edited once", () => {
    expect(label(tool("1", "Write", { file_path: "a" }), tool("2", "Edit", { file_path: "a" }))).toBe(
      "Created a file",
    );
  });

  it("tells of messages, with the name when all went to one", () => {
    const send = (id: string, to: string, more = {}) => tool(id, "SendMessage", { to, message: "Hi" }, more);
    expect(label(send("1", "Analysis"), send("2", "Analysis"))).toBe("Messaged Analysis 2 times");
    expect(label(send("1", "Analysis"), send("2", "Design"), send("3", "Design"))).toBe("Sent 3 messages");
    expect(label(send("1", "a1661cdf130779a05"))).toBe("Messaged an agent");
    expect(label(tool("1", "Bash"), peer("q"))).toBe("Received a message, ran a command");
    expect(label(peer("q"), peer("r"), task("d"))).toBe("Received 2 messages, a background task ended");
  });

  it("names plain thinking", () => {
    expect(label(thinking("h"))).toBe("Thought about it");
  });
});

describe("singleLabel", () => {
  const single = (entry: Parameters<typeof singleLabel>[1]) => singleLabel(i18n.getFixedT("en", "chat"), entry);

  it("says what a command is for, else the command", () => {
    const command = (input: object) => tool("1", "Bash", input, { title: "Bash: npm test" });
    expect(single(command({ command: "npm test", description: "Run the tests" }))).toBe("Run the tests");
    expect(single(command({ command: "npm test" }))).toBe("npm test");
  });

  it("begins with who wrote what", () => {
    expect(single(peer("q", "Analysis", "Which login\n\ndo we keep?"))).toBe(
      "Message from Analysis: Which login do we keep?",
    );
    expect(single(peer("q", "a1661cdf130779a05", "Done"))).toBe("Message from an agent: Done");
    expect(single(peer("q", "", "Done"))).toBe("Message from another session: Done");
    expect(single(peer("q", "", "Done", { agent: true }))).toBe("Message from an agent: Done");
    expect(single(peer("r", "Analysis", "## Result\n**Two** ways in `__init__`"))).toBe(
      "Message from Analysis: Result Two ways in __init__",
    );
  });

  it("tells how a background task ended", () => {
    expect(single(task("d", "Build", "failed"))).toBe("Background task failed: Build");
  });

  it("names a session that Claude opened, not one that it could not open", () => {
    const open = (status: "done" | "failed") =>
      tool("1", "mcp__owlroom-lead__open_session", { name: "Analysis", task: "Read" }, { status });
    expect(single(open("done"))).toBe("Opened Analysis");
    expect(single(open("failed"))).toBeNull();
    // The name was taken.
    const second = tool("1", "mcp__owlroom-lead__open_session", { name: "Analysis", task: "Read" }, {
      result: 'Opened. Its name is "Analysis 2".',
    });
    expect(single(second)).toBe("Opened Analysis 2");
  });
});

it("counts the calls that failed", () => {
  expect(countWork([task("d", "x", "failed"), peer("q")]).failed).toBe(1);
  expect(countWork([tool("1", "Bash", {}, { status: "failed" }), tool("2", "Bash")]).failed).toBe(1);
});
