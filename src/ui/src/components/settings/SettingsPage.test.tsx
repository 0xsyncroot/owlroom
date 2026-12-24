// @vitest-environment happy-dom

import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const db = vi.hoisted(() => new Map<string, string>());

vi.mock("../../services/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauri")>()),
  listAppSettingsWithPrefix: vi.fn(() => Promise.resolve([...db.entries()])),
  getAppSetting: vi.fn((key: string) => Promise.resolve(db.get(key) ?? null)),
  setAppSetting: vi.fn((key: string, value: string) => {
    db.set(key, value);
    return Promise.resolve();
  }),
  deleteAppSetting: vi.fn((key: string) => {
    db.delete(key);
    return Promise.resolve();
  }),
  getDocumentsSettings: vi.fn(() =>
    Promise.resolve({
      enabled: true,
      available: true,
      unavailable_reason: null,
      cdn_allowlist: [],
      default_cdn_allowlist: [],
      claude_artifacts_mode: "prefer_documents",
    }),
  ),
}));

vi.mock("@tauri-apps/api/core", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@tauri-apps/api/core")>()),
  invoke: vi.fn(() => Promise.reject(new Error("no backend in this test"))),
}));

vi.mock("react-i18next", () => ({
  initReactI18next: { type: "3rdParty", init: () => undefined },
  useTranslation: () => ({
    t: (key: string, values?: Record<string, unknown>) =>
      values?.count !== undefined ? `${key}:${String(values.count)}` : key,
  }),
}));

import { invoke } from "@tauri-apps/api/core";
import { getDocumentsSettings } from "../../services/tauri";
import { useAppStore } from "../../stores/useAppStore";
import { cleanupUi, renderUi } from "../ui/test-render";
import { SettingsPage } from "./SettingsPage";

const sleep = (ms: number) => act(async () => new Promise<void>((r) => setTimeout(r, ms)));

function setValue(el: HTMLInputElement, value: string) {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(el, value);
  return act(async () => {
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

function navButton(container: HTMLElement, label: string): HTMLButtonElement {
  const found = Array.from(container.querySelectorAll<HTMLButtonElement>("nav button")).find((b) =>
    b.textContent?.startsWith(label),
  );
  if (!found) throw new Error(`No nav button for ${label}`);
  return found;
}

describe("SettingsPage", () => {
  beforeEach(() => {
    db.clear();
    vi.mocked(invoke).mockClear();
    vi.mocked(getDocumentsSettings).mockClear();
    useAppStore.setState({ settingsOpen: true, settingsSection: "appearance", settingsFocus: null });
  });

  afterEach(async () => {
    await cleanupUi();
  });

  it("leaves search mode when a nav section is clicked", async () => {
    const { container } = await renderUi(<SettingsPage />);
    await sleep(50);

    const search = container.querySelector<HTMLInputElement>("input[type='search']");
    if (!search) throw new Error("Expected the search field");
    await setValue(search, "font");
    expect(container.querySelector("section[aria-label='search_results_label']")).not.toBeNull();

    await act(async () => navButton(container, "settings:nav_git_worktrees").click());
    await sleep(50);

    expect(useAppStore.getState().settingsSection).toBe("git");
    expect(search.value).toBe("");
    expect(container.querySelector("section[aria-label='search_results_label']")).toBeNull();
  });

  it("clears Modified only when the section changes", async () => {
    const { container } = await renderUi(<SettingsPage />);
    await sleep(50);
    const chip = Array.from(container.querySelectorAll("button")).find((b) =>
      b.textContent?.includes("filter_modified_only"),
    );
    await act(async () => chip?.click());
    expect(container.querySelector("section[aria-label='search_results_label']")).not.toBeNull();

    await act(async () => navButton(container, "settings:nav_git_worktrees").click());
    await sleep(50);
    expect(container.querySelector("section[aria-label='search_results_label']")).toBeNull();
  });

  const row = (container: HTMLElement, id: string) =>
    container.querySelector<HTMLElement>(`[data-setting-id='${id}']`);
  /** Waits for the scroll to a row of the page. How long the page itself takes
   *  to load says nothing about it, and under load that is seconds. */
  const settled = async (done: () => boolean) => {
    for (let i = 0; i < 60 && !done(); ) {
      if (!document.querySelector("[data-page-loading]")) i += 1;
      await sleep(50);
    }
  };

  it("shows the Modified tag and updates the nav count when a tracked setting changes", async () => {
    useAppStore.setState({ settingsSection: "editor" });
    const { container } = await renderUi(<SettingsPage />);
    await settled(() => row(container, "editor-minimap") !== null);
    await sleep(50);

    expect(container.textContent).not.toContain("row_modified");
    expect(navButton(container, "settings:nav_appearance_editor").querySelector("[aria-label^='nav_modified_count_aria']")).toBeNull();

    const minimap = container.querySelector<HTMLButtonElement>("[role='switch'][aria-label='editor_minimap_label']");
    if (!minimap) throw new Error("Expected the minimap switch");
    await act(async () => minimap.click());
    // The nav re-reads stored values shortly after the row announces the change.
    await sleep(400);

    expect(container.querySelector("[data-setting-id='editor-minimap']")?.textContent).toContain("row_modified");
    expect(navButton(container, "settings:nav_appearance_editor").textContent).toContain("1");
  });

  it("gives every themed row the same Modified treatment as the other rows", async () => {
    db.set("theme_mode", "light");
    useAppStore.setState({ settingsSection: "appearance", themeMode: "light" });
    const { container } = await renderUi(<SettingsPage />);
    await settled(() => row(container, "color-theme") !== null);
    await sleep(50);
    expect(container.querySelector("[data-setting-id='color-theme']")?.textContent).toContain("row_modified");
  });

  const currentPage = (container: HTMLElement) =>
    container.querySelector("nav [aria-current='page']")?.textContent;

  // Links, `/config <section>` and saved state still name the pages from
  // before the merge.
  it.each([
    ["editor", "nav_appearance_editor", "section-editor"],
    ["storage", "nav_git_worktrees", "section-storage"],
    ["keyboard", "nav_keyboard_notifications", "section-keyboard"],
    ["notifications", "nav_keyboard_notifications", "section-notifications"],
    ["apps", "nav_general", "section-apps"],
    ["cli", "nav_general", "section-cli"],
    ["help", "nav_general", "section-help"],
    ["claude-flags", "nav_claude", "section-claude-flags"],
    ["new-chat-defaults", "nav_agents_providers", "default-model"],
    ["experimental", "nav_other_agents", "claudette-mcp"],
    ["documents", "nav_other_agents", "documents-enabled"],
    ["plugins", "nav_advanced", "part-plugins"],
    ["diagnostics", "nav_advanced", "part-diagnostics"],
  ])("opens the old section %s on its new page, at its place", async (section, page, anchor) => {
    useAppStore.setState({ settingsSection: section });
    const { container } = await renderUi(<SettingsPage />);
    await settled(() => row(container, anchor)?.dataset.highlight !== undefined);
    expect(currentPage(container)).toContain(`settings:${page}`);
    expect(row(container, anchor)?.dataset.highlight).toBeDefined();
  });

  it.each(["automation", "usage", "nope", null])("opens General for %s", async (section) => {
    useAppStore.setState({ settingsSection: section });
    const { container } = await renderUi(<SettingsPage />);
    await settled(() => row(container, "language") !== null);
    expect(currentPage(container)).toContain("settings:nav_general");
    expect(row(container, "language")).not.toBeNull();
  });

  it("opens the Claude page when a sign-in problem leads here", async () => {
    useAppStore.setState({ settingsSection: "models", settingsFocus: "claude-auth" });
    const { container } = await renderUi(<SettingsPage />);
    await settled(() => row(container, "claude-session-view") !== null);
    expect(currentPage(container)).toContain("settings:nav_claude");
    expect(useAppStore.getState().settingsSection).toBe("claude");
  });

  it("keeps every part of Advanced closed, and fetches nothing, until one is opened", async () => {
    useAppStore.setState({ settingsSection: "advanced" });
    const { container } = await renderUi(<SettingsPage />);
    await settled(() => row(container, "part-diagnostics") !== null);
    const headers = Array.from(
      container.querySelectorAll<HTMLButtonElement>("[data-setting-id^='part-'] button"),
    );
    expect(headers).toHaveLength(8);
    expect(headers.every((h) => h.getAttribute("aria-expanded") === "false")).toBe(true);
    const reads = () => vi.mocked(invoke).mock.calls.map(([command]) => command);
    expect(reads()).not.toContain("get_diagnostics_settings");
    expect(getDocumentsSettings).not.toHaveBeenCalled();

    await act(async () => headers[7].click());
    await settled(() => reads().includes("get_diagnostics_settings"));
    expect(headers[7].getAttribute("aria-expanded")).toBe("true");
    expect(reads()).toContain("get_diagnostics_settings");
    expect(getDocumentsSettings).not.toHaveBeenCalled();

    await act(async () => headers[7].click());
    expect(headers[7].getAttribute("aria-expanded")).toBe("false");
  });

  it("opens the fold a search result is in and marks its row", async () => {
    useAppStore.setState({ settingsSection: "general" });
    const { container } = await renderUi(<SettingsPage />);
    await sleep(50);
    const search = container.querySelector<HTMLInputElement>("input[type='search']");
    if (!search) throw new Error("Expected the search field");
    await setValue(search, "general_tray_icon_style");
    const hit = Array.from(
      container.querySelectorAll<HTMLButtonElement>("section[aria-label='search_results_label'] button"),
    ).find((b) => b.textContent?.includes("general_tray_icon_style"));
    if (!hit) throw new Error("Expected the tray icon style result");
    await act(async () => hit.click());
    await settled(() => row(container, "tray-icon-style")?.dataset.highlight !== undefined);
    expect(currentPage(container)).toContain("settings:nav_advanced");
    expect(row(container, "tray-icon-style")?.dataset.highlight).toBeDefined();
  });
});
