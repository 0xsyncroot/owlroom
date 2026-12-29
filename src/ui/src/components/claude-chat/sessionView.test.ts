import { describe, expect, it } from "vitest";
import {
  callTerminal,
  chooseView,
  FRESH_VIEW,
  isClaudeCommand,
  menuAfterMs,
  opensPanel,
  ownPanel,
  reasonOver,
  shownView,
} from "./sessionView";

describe("the view of a session", () => {
  it("follows the setting until one is chosen", () => {
    expect(shownView(FRESH_VIEW, "chat")).toBe("chat");
    expect(shownView(FRESH_VIEW, "terminal")).toBe("terminal");
    expect(shownView(chooseView(FRESH_VIEW, "chat"), "terminal")).toBe("chat");
  });

  it("shows the terminal while Claude needs it, then the chat again", () => {
    const called = callTerminal(FRESH_VIEW, "start");
    expect(shownView(called, "chat")).toBe("terminal");
    expect(shownView(reasonOver(called, "start"), "chat")).toBe("chat");
    // Something else being over says nothing about it.
    expect(shownView(reasonOver(called, "command"), "chat")).toBe("terminal");
  });

  it("stays in the terminal when it was chosen by hand meanwhile", () => {
    const chosen = chooseView(callTerminal(FRESH_VIEW, "command"), "terminal");
    expect(shownView(reasonOver(chosen, "command"), "chat")).toBe("terminal");
  });

  it("does not come back for a reason the person went away from", () => {
    const declined = chooseView(callTerminal(FRESH_VIEW, "start"), "chat");
    expect(shownView(callTerminal(declined, "start"), "chat")).toBe("chat");
    // The next start is another matter.
    const next = callTerminal(reasonOver(declined, "start"), "start");
    expect(shownView(next, "chat")).toBe("terminal");
  });
});

it("tells Claude's commands from paths and other text", () => {
  expect(isClaudeCommand("/model")).toBe(true);
  expect(isClaudeCommand(" /plugin:do it now")).toBe(true);
  expect(isClaudeCommand("/etc/hosts is wrong")).toBe(false);
  expect(isClaudeCommand("see /model")).toBe(false);
});

it("knows the commands that continue in the terminal", () => {
  expect(["/mcp", "/model ", "/rewind", "/add-dir"].map(opensPanel)).toEqual([
    true, true, true, true,
  ]);
  expect(["/model opus", "/compact", "/add-dirs x", "hello"].map(opensPanel)).toEqual([
    false, false, false, false,
  ]);
  // The app shows what these ask.
  expect(["/add-dir /work/my docs", "/cd /work/other"].map(opensPanel)).toEqual([false, false]);
  expect(["/mcp", "/my-own", "/cd /work/other"].map(menuAfterMs)).toEqual([0, 1500, 10_000]);
  expect(menuAfterMs("/resume 4f0c")).toBe(10_000);
    expect(["/btw why?", "/btw", "/btwice"].map(menuAfterMs)).toEqual([10_000, 10_000, 1500]);
});

it("shows by itself what the program of a session lets it", () => {
  const own = (agent: "claude" | "codex" | "antigravity") =>
    ["/model", "/mcp", "/skills", "/resume ", "/rewind"].map((command) => ownPanel(command, agent));
  expect(own("claude")).toEqual(["model", "mcp", "skills", "resume", "rewind"]);
  expect(own("codex")).toEqual(["model", "mcp", "skills", null, null]);
  expect(own("antigravity")).toEqual(["model", "mcp", null, null, null]);
  expect(["/continue", "/checkpoint", "/undo"].map((text) => ownPanel(text, "claude"))).toEqual(["resume", "rewind", "rewind"]);
  expect(["/resume 4f0c", "/tasks", "resume"].map((text) => ownPanel(text, "claude"))).toEqual([null, null, null]);
});
