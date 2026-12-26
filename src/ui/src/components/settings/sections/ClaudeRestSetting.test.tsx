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
import { ClaudeRestSetting } from "./ClaudeRestSetting";

const checked = (root: HTMLElement) =>
  root.querySelector('[role="radio"][aria-checked="true"]')?.textContent;
const press = (root: HTMLElement, label: string) =>
  actUi(() => [...root.querySelectorAll("button")].find((b) => b.textContent === label)?.click());

beforeEach(() => {
  tauri.getAppSetting.mockReset().mockResolvedValue(null);
  tauri.setAppSetting.mockReset().mockResolvedValue();
});
afterEach(cleanupUi);

describe("ClaudeRestSetting", () => {
  it("lets sessions rest after 15 minutes until something else is chosen", async () => {
    const { container } = await renderUi(<ClaudeRestSetting />);
    expect(checked(container)).toBe("15 min");
    expect(container.textContent).not.toContain("Modified");
    expect(defaultOf("claude_rest_after_minutes")).toBe("15");
    expect(isKeyModified("claude_rest_after_minutes", "0")).toBe(true);
  });

  it("saves Never, and Reset brings the default back", async () => {
    const { container } = await renderUi(<ClaudeRestSetting />);
    await press(container, "Never");
    expect(tauri.setAppSetting).toHaveBeenLastCalledWith("claude_rest_after_minutes", "0");
    await press(container, "Reset");
    expect(tauri.setAppSetting).toHaveBeenLastCalledWith("claude_rest_after_minutes", "15");
    expect(checked(container)).toBe("15 min");
  });

  it("keeps the saved choice on screen when saving fails", async () => {
    tauri.getAppSetting.mockResolvedValue("60");
    tauri.setAppSetting.mockRejectedValue(new Error("disk full"));
    const { container } = await renderUi(<ClaudeRestSetting />);
    await press(container, "Never");
    expect(checked(container)).toBe("60 min");
    expect(container.querySelector('[role="alert"]')?.textContent).toContain("disk full");
  });
});
