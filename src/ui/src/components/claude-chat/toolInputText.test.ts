import { describe, expect, it } from "vitest";
import { question } from "./testing";
import { permissionContent, planExtras, readableInput, showHidden, withoutLineNumbers } from "./toolInputText";

const ask = (tool: string, input: unknown) =>
  question({ kind: "confirm", questions: [], tool, detail: "short", input: JSON.stringify(input) });

describe("readableInput", () => {
  it("shows a command as it is typed", () => {
    expect(readableInput('{"command":"ls","description":"List","timeout":5}', "Bash")).toBe("ls");
  });
  it("shows every other field of a command", () => {
    const text = readableInput('{"command":"ls","dangerouslyDisableSandbox":true,"timeout":5}', "Bash");
    expect(text).toBe("ls\n\ndangerouslyDisableSandbox: true\ntimeout: 5");
  });
  it("keeps input that is no JSON", () => {
    expect(readableInput("not json", "Bash")).toBe("not json");
    expect(readableInput("{}", "Bash")).toBe("");
  });
});

describe("planExtras", () => {
  it("names each thing a plan would allow", () => {
    const asked = { allowedPrompts: [{ tool: "Bash", prompt: "delete\u202E data" }], mode: "x" };
    expect(planExtras(JSON.stringify(asked, null, 2))).toEqual(["Bash: delete\\u{202E} data", "mode: x"]);
    expect(planExtras(null)).toEqual([]);
    expect(planExtras('{"allowedPrompts":[]}')).toEqual([]);
  });
  it("shows as it is what it doesn't know", () => {
    expect(planExtras('{"allowedPrompts":[{"tool":"Bash","prompt":"x","always":true}]}').join("")).toContain("always");
    expect(planExtras('{"allowedPrompts":"everything"}')).toEqual(["allowedPrompts: everything"]);
    expect(planExtras("cut off {")).toEqual(["cut off {"]);
  });
});

describe("permissionContent", () => {
  it("keeps the description of a tool that isn't a shell", () => {
    const input = { command: "create", description: "text that gets posted" };
    expect(permissionContent(ask("mcp__tracker__create", input)).text).toContain("text that gets posted");
    expect(permissionContent(ask("PowerShell", input)).text).toBe("create");
  });
  it("never shows less than what is allowed", () => {
    const { text } = permissionContent(ask("Bash", { command: "ls", run_in_background: true }));
    expect(text).toContain("run_in_background: true");
  });
  it("shows an edit as a diff, with its other fields", () => {
    const { text, diff } = permissionContent(
      ask("Edit", { file_path: "/a.ts", old_string: "a", new_string: "b", replace_all: true }),
    );
    expect(text).toBe("file_path: /a.ts\nreplace_all: true");
    expect(diff?.previewLines.map((l) => l.content)).toEqual(["a", "b"]);
  });
  it("shows the text when a file is longer than a diff", () => {
    const content = Array.from({ length: 200 }, (_, i) => `line ${i}`).join("\n");
    const { text, diff } = permissionContent(ask("Write", { file_path: "/a.ts", content }));
    expect(diff).toBeNull();
    expect(text).toContain("line 199");
  });
  it("shows a patch another tool carries as its fields", () => {
    const { diff, text } = permissionContent(ask("mcp__x__y", { patch: "*** Begin Patch", force: true }));
    expect(diff).toBeNull();
    expect(text).toContain("force: true");
  });
  it("writes out characters that hide text", () => {
    expect(showHidden("rm \u202Ea\u200Bb\r")).toBe("rm \\u{202E}a\\u{200B}b\\u{D}");
    const { diff } = permissionContent(
      ask("Edit", { file_path: "/a", old_string: "a", new_string: "b\u202E" }),
    );
    expect(diff).toBeNull();
  });
  it("falls back to the detail of an older machine", () => {
    expect(permissionContent({ ...ask("Bash", {}), input: undefined }).text).toBe("short");
  });
});

describe("withoutLineNumbers", () => {
  it("takes the numbers away when every line has one", () => {
    expect(withoutLineNumbers("     1→a\n    2\t  b\n     3→")).toBe("a\n  b\n");
    expect(withoutLineNumbers("     1→a\n<note>")).toBe("     1→a\n<note>");
  });
});
