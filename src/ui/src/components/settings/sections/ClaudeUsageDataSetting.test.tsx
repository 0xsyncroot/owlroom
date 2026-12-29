// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const tauri = vi.hoisted(() => ({
  getAppSetting: vi.fn<(key: string) => Promise<string | null>>(),
  setAppSetting: vi.fn<(key: string, value: string) => Promise<void>>(),
  openUrl: vi.fn<(url: string) => Promise<void>>(),
}));
vi.mock("../../../services/tauri", () => tauri);

import "../../../i18n";
import { HELP_PRIVACY_URL } from "../../../helpUrls";
import { actUi, cleanupUi, renderUi } from "../../ui/test-render";
import { ClaudeUsageDataSetting } from "./ClaudeUsageDataSetting";

const KEY = "claude_usage_data_enabled";
const toggle = (root: HTMLElement) => root.querySelector<HTMLButtonElement>('[role="switch"]');
const isOn = (root: HTMLElement) => toggle(root)?.getAttribute("aria-checked");
const press = (root: HTMLElement, label: string) =>
  actUi(() => [...root.querySelectorAll("button")].find((b) => b.textContent === label)?.click());

beforeEach(() => {
  tauri.getAppSetting.mockReset().mockResolvedValue(null);
  tauri.setAppSetting.mockReset().mockResolvedValue();
  tauri.openUrl.mockReset().mockResolvedValue();
});
afterEach(cleanupUi);

describe("ClaudeUsageDataSetting", () => {
  it("is on, as in Claude Code itself, until somebody turns it off", async () => {
    const { container } = await renderUi(<ClaudeUsageDataSetting />);
    expect(isOn(container)).toBe("true");
    expect(container.textContent).not.toContain("Modified");

    await actUi(() => toggle(container)?.click());
    expect(tauri.setAppSetting).toHaveBeenLastCalledWith(KEY, "false");
    expect(isOn(container)).toBe("false");

    await press(container, "Reset");
    expect(tauri.setAppSetting).toHaveBeenLastCalledWith(KEY, "true");
  });

  it("does not look off when that could not be saved", async () => {
    tauri.setAppSetting.mockRejectedValue(new Error("disk full"));
    const { container } = await renderUi(<ClaudeUsageDataSetting />);
    await actUi(() => toggle(container)?.click());
    expect(isOn(container)).toBe("true");
    expect(container.querySelector('[role="alert"]')?.textContent).toContain("disk full");
  });

  it("opens the page that says which data goes where", async () => {
    tauri.getAppSetting.mockResolvedValue("false");
    const { container } = await renderUi(<ClaudeUsageDataSetting />);
    expect(isOn(container)).toBe("false");
    await press(container, "Which data goes where");
    expect(tauri.openUrl).toHaveBeenCalledWith(HELP_PRIVACY_URL);
  });
});
