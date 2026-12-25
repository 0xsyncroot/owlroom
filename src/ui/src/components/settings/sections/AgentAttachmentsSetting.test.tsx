// @vitest-environment happy-dom

import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const services = vi.hoisted(() => ({
  listBuiltinOwlroomPlugins: vi.fn(),
  setBuiltinOwlroomPluginEnabled: vi.fn(),
}));

vi.mock("../../../services/owlroomPlugins", () => services);
vi.mock("react-i18next", () => ({
  initReactI18next: { type: "3rdParty", init: () => undefined },
  useTranslation: () => ({ t: (key: string) => key }),
}));

import { cleanupUi, renderUi } from "../../ui/test-render";
import { AgentAttachmentsSetting } from "./AgentAttachmentsSetting";

let enabled = true;
const render = async () => (await renderUi(<AgentAttachmentsSetting />)).container;
const toggle = (c: HTMLElement) => c.querySelector<HTMLButtonElement>('[role="switch"]');

// Stood on the Plugins page before, as the only built-in plugin.
describe("AgentAttachmentsSetting", () => {
  beforeEach(() => {
    enabled = true;
    services.listBuiltinOwlroomPlugins.mockReset();
    services.listBuiltinOwlroomPlugins.mockImplementation(() =>
      Promise.resolve([{ name: "send_to_user", title: "Send file", description: "", enabled }]),
    );
    services.setBuiltinOwlroomPluginEnabled.mockReset();
    services.setBuiltinOwlroomPluginEnabled.mockImplementation((_name: string, next: boolean) => {
      enabled = next;
      return Promise.resolve();
    });
  });
  afterEach(cleanupUi);

  it("turns the built-in tool off and shows what the core stored", async () => {
    const c = await render();
    expect(toggle(c)?.getAttribute("aria-checked")).toBe("true");
    await act(async () => toggle(c)?.click());
    expect(services.setBuiltinOwlroomPluginEnabled).toHaveBeenCalledWith("send_to_user", false);
    expect(toggle(c)?.getAttribute("aria-checked")).toBe("false");
  });

  it("keeps the old value and says why when saving fails", async () => {
    services.setBuiltinOwlroomPluginEnabled.mockRejectedValueOnce(new Error("database is locked"));
    const c = await render();
    await act(async () => toggle(c)?.click());
    expect(toggle(c)?.getAttribute("aria-checked")).toBe("true");
    expect(c.querySelector('[role="alert"]')?.textContent).toContain("database is locked");
  });

  it("shows a load error on a switch that can't be used", async () => {
    services.listBuiltinOwlroomPlugins.mockRejectedValueOnce(new Error("database is locked"));
    const c = await render();
    expect(toggle(c)?.disabled).toBe(true);
    expect(c.querySelector('[role="alert"]')?.textContent).toContain("database is locked");
  });
});
