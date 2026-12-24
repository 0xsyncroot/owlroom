// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const tauri = vi.hoisted(() => ({
  getAppSetting: vi.fn<(key: string) => Promise<string | null>>(),
  setAppSetting: vi.fn<(key: string, value: string) => Promise<void>>(),
}));
vi.mock("../../../services/tauri", () => tauri);

import "../../../i18n";
import { actUi, cleanupUi, renderUi } from "../../ui/test-render";
import { defaultOf, isKeyModified } from "../registry";
import { ClaudeOpenModeSetting } from "./ClaudeOpenModeSetting";

const checked = (root: HTMLElement) =>
  root.querySelector('[role="radio"][aria-checked="true"]')?.textContent;
const press = (root: HTMLElement, label: string) =>
  actUi(() => [...root.querySelectorAll("button")].find((b) => b.textContent === label)?.click());

beforeEach(() => {
  tauri.getAppSetting.mockReset().mockResolvedValue(null);
  tauri.setAppSetting.mockReset().mockResolvedValue();
});
afterEach(cleanupUi);

describe("ClaudeOpenModeSetting", () => {
  it("opens Claude with permissions bypassed until something else is chosen", async () => {
    const { container } = await renderUi(<ClaudeOpenModeSetting />);
    expect(checked(container)).toBe("Permissions bypassed");
    expect(container.textContent).not.toContain("Modified");
    expect(defaultOf("claude_open_mode")).toBe("bypass");
    expect(isKeyModified("claude_open_mode", "cli")).toBe(true);
  });

  it("saves My CLI settings, and Reset brings the default back", async () => {
    const { container } = await renderUi(<ClaudeOpenModeSetting />);
    await press(container, "My CLI settings");
    expect(tauri.setAppSetting).toHaveBeenLastCalledWith("claude_open_mode", "cli");
    expect(container.textContent).toContain("Modified");

    await press(container, "Reset");
    expect(tauri.setAppSetting).toHaveBeenLastCalledWith("claude_open_mode", "bypass");
    expect(checked(container)).toBe("Permissions bypassed");
  });

  it("keeps the saved choice on screen when saving fails", async () => {
    tauri.getAppSetting.mockResolvedValue("cli");
    tauri.setAppSetting.mockRejectedValue(new Error("disk full"));
    const { container } = await renderUi(<ClaudeOpenModeSetting />);
    await press(container, "Permissions bypassed");
    expect(checked(container)).toBe("My CLI settings");
    expect(container.querySelector('[role="alert"]')?.textContent).toContain("disk full");
  });
});
