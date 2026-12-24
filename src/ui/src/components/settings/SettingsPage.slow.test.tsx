// @vitest-environment happy-dom
// The place a link leads to is still found when the page loads slowly.

import { act } from "react";
import { afterEach, expect, it, vi } from "vitest";

const page = vi.hoisted(() => {
  let load = () => {};
  const loaded = new Promise<void>((resolve) => (load = resolve));
  return { loaded, load: () => load() };
});

vi.mock("./pages/GitPage", async () => {
  await page.loaded;
  return { GitPage: () => <div data-setting-id="section-storage">Storage</div> };
});
vi.mock("@tauri-apps/api/core", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@tauri-apps/api/core")>()),
  invoke: vi.fn(() => Promise.resolve(null)),
}));

import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import { cleanupUi, renderUi } from "../ui/test-render";
import { SettingsPage } from "./SettingsPage";

afterEach(async () => {
  await cleanupUi();
  vi.useRealTimers();
});

it("goes to the place once the page is there, however long that took", async () => {
  vi.useFakeTimers();
  useAppStore.setState({ settingsOpen: true, settingsSection: "storage", settingsFocus: null });
  const { container } = await renderUi(<SettingsPage />);
  const pass = (ms: number) => act(async () => void (await vi.advanceTimersByTimeAsync(ms)));
  await pass(10_000);
  const row = () => container.querySelector<HTMLElement>("[data-setting-id='section-storage']");
  expect(row()).toBeNull();

  page.load();
  await vi.waitFor(async () => {
    await pass(100);
    expect(row()?.dataset.highlight).toBe("true");
  });
});
