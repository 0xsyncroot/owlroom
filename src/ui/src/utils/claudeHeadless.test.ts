import { describe, expect, it } from "vitest";
import { CLAUDE_HEADLESS_ENABLED, canRunInBackground } from "./claudeHeadless";
import en from "../locales/en/factory.json";

describe("claude headless switch", () => {
  it("is off in this build, with the reason people see", () => {
    expect(CLAUDE_HEADLESS_ENABLED).toBe(false);
    expect(en.create.claude_off).toBe(
      "Claude runs in the native CLI in this build, so factories cannot run it in the background.",
    );
  });

  it("allows background work only on another agent's harness", () => {
    expect(canRunInBackground([])).toBe(false);
    expect(canRunInBackground([{}, { runtimeHarness: "claude_code" }])).toBe(false);
    expect(canRunInBackground([{}, { runtimeHarness: "codex_app_server" }])).toBe(true);
  });

  it("allows everything once Claude may run headless", () => {
    expect(canRunInBackground([{}], true)).toBe(true);
  });
});
