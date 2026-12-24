// @vitest-environment happy-dom

import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const db = vi.hoisted(() => new Map<string, string>());

vi.mock("../../../services/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../services/tauri")>()),
  getAppSetting: vi.fn((key: string) => Promise.resolve(db.get(key) ?? null)),
  setAppSetting: vi.fn((key: string, value: string) => {
    db.set(key, value);
    return Promise.resolve();
  }),
}));

vi.mock("react-i18next", () => ({
  initReactI18next: { type: "3rdParty", init: () => undefined },
  useTranslation: () => ({ t: (key: string) => key }),
}));

import { getAppSetting, setAppSetting } from "../../../services/tauri";
import { cleanupUi, renderUi } from "../../ui/test-render";
import { OtherAgentDefaults } from "./OtherAgentDefaults";

const render = async () => (await renderUi(<OtherAgentDefaults />)).container;
const row = (c: HTMLElement, id: string) => {
  const el = c.querySelector<HTMLElement>(`[data-setting-id="${id}"]`);
  if (!el) throw new Error(`No row ${id}`);
  return el;
};
const toggle = (c: HTMLElement, id: string) => {
  const el = row(c, id).querySelector<HTMLButtonElement>('[role="switch"]');
  if (!el) throw new Error(`No switch in ${id}`);
  return el;
};

// These rows stood in ModelSettings before; same keys, same rules.
describe("OtherAgentDefaults", () => {
  beforeEach(() => {
    db.clear();
    vi.clearAllMocks();
  });
  afterEach(cleanupUi);

  it.each(["opus", "gpt-5.4"])("shows plan mode while the default model is %s", async (model) => {
    db.set("default_model", model);
    if (model !== "opus") db.set("default_agent_backend", "codex");
    db.set("default_plan_mode", "true");
    const c = await render();
    expect(toggle(c, "default-plan-mode").getAttribute("aria-checked")).toBe("true");
  });

  it("loads the stored values and marks them as modified", async () => {
    db.set("default_effort", "high");
    db.set("default_show_thinking", "true");
    const c = await render();
    expect(row(c, "default-effort").querySelector("select")?.value).toBe("high");
    expect(row(c, "default-effort").textContent).toContain("row_modified");
    expect(toggle(c, "default-show-thinking").getAttribute("aria-checked")).toBe("true");
    expect(row(c, "default-plan-mode").textContent).not.toContain("row_modified");
  });

  it.each([
    ["default-show-thinking", "default_show_thinking"],
    ["default-plan-mode", "default_plan_mode"],
    ["default-fast-mode", "default_fast_mode"],
  ])("saves %s, and its reset puts the default back", async (id, key) => {
    // A model with a fast mode, so its switch can be used.
    db.set("default_model", "claude-fable-5-2");
    const c = await render();
    await act(async () => toggle(c, id).click());
    expect(setAppSetting).toHaveBeenLastCalledWith(key, "true");
    expect(row(c, id).textContent).toContain("row_modified");
    await act(async () =>
      row(c, id).querySelector<HTMLButtonElement>('[aria-label="row_reset_aria"]')?.click(),
    );
    expect(setAppSetting).toHaveBeenLastCalledWith(key, "false");
    expect(toggle(c, id).getAttribute("aria-checked")).toBe("false");
  });

  it("saves the effort", async () => {
    const c = await render();
    const select = row(c, "default-effort").querySelector("select");
    if (!select) throw new Error("No effort choice");
    await act(async () => {
      select.value = "high";
      select.dispatchEvent(new Event("change", { bubbles: true }));
    });
    expect(setAppSetting).toHaveBeenCalledWith("default_effort", "high");
  });

  it("switches back and says why when saving fails", async () => {
    vi.mocked(setAppSetting).mockRejectedValueOnce("database is locked");
    const c = await render();
    await act(async () => toggle(c, "default-plan-mode").click());
    expect(toggle(c, "default-plan-mode").getAttribute("aria-checked")).toBe("false");
    expect(c.querySelector('[role="alert"]')?.textContent).toBe("database is locked");
  });

  it("follows the default model: Codex wording, and no fast mode where there is none", async () => {
    db.set("default_model", "haiku");
    const c = await render();
    expect(toggle(c, "default-fast-mode").disabled).toBe(true);
    expect(getAppSetting).toHaveBeenCalledWith("default_agent_backend");
  });
});
