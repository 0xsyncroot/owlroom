// @vitest-environment happy-dom

import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("react-i18next", () => ({
  initReactI18next: { type: "3rdParty", init: () => undefined },
  useTranslation: () => ({
    t: (key: string, values?: Record<string, unknown>) =>
      values?.count !== undefined ? `${key}:${String(values.count)}` : key,
  }),
}));

import { useAppStore } from "../../stores/useAppStore";
import type { Repository } from "../../types/repository";
import { cleanupUi, renderUi } from "../ui/test-render";
import { SettingsSidebar } from "./SettingsSidebar";

const shop: Repository = {
  id: "r1",
  path: "/code/shop",
  name: "Shop",
  path_slug: "shop",
  icon: null,
  created_at: "2026-01-01T00:00:00Z",
  setup_script: null,
  custom_instructions: null,
  sort_order: 0,
  branch_rename_preferences: null,
  setup_script_auto_run: false,
  archive_script: null,
  archive_script_auto_run: false,
  base_branch: null,
  default_remote: null,
  path_valid: true,
  required_inputs: null,
  remote_connection_id: null,
};

const labels = (container: HTMLElement) =>
  Array.from(container.querySelectorAll("nav button"), (b) => b.textContent ?? "");

describe("SettingsSidebar", () => {
  beforeEach(() => {
    useAppStore.setState({ settingsOpen: true, settingsSection: "general", repositories: [] });
  });
  afterEach(cleanupUi);

  it("lists ten pages, and no Automation, Usage or Experimental page", async () => {
    const { container } = await renderUi(<SettingsSidebar activeId="general" />);
    expect(labels(container).filter((l) => l.startsWith("settings:"))).toEqual([
      "settings:nav_general",
      "settings:nav_claude",
      "settings:nav_claude_code_plugins_sentence",
      "settings:nav_agents_providers",
      "settings:nav_other_agents",
      "settings:nav_pinned_prompts_sentence",
      "settings:nav_git_worktrees",
      "settings:nav_appearance_editor",
      "settings:nav_keyboard_notifications",
      "settings:nav_advanced",
    ]);
  });

  it("marks the page on screen and shows how many of its settings changed", async () => {
    const { container } = await renderUi(
      <SettingsSidebar activeId="git" modifiedCounts={{ git: 2 }} />,
    );
    const current = container.querySelectorAll("nav [aria-current='page']");
    expect(current).toHaveLength(1);
    expect(current[0].textContent).toContain("settings:nav_git_worktrees");
    expect(current[0].textContent).toContain("2");
  });

  it("lists the projects after the pages and opens one", async () => {
    useAppStore.setState({ repositories: [shop] });
    const { container } = await renderUi(<SettingsSidebar activeId="general" />);
    expect(container.textContent).toContain("settings:group_repositories");
    const button = Array.from(container.querySelectorAll<HTMLButtonElement>("nav button")).find((b) =>
      b.textContent?.includes("Shop"),
    );
    if (!button) throw new Error("Expected the project");
    expect(labels(container).at(-1)).toContain("Shop");
    await act(async () => button.click());
    expect(useAppStore.getState().settingsSection).toBe("repo:r1");
  });
});
