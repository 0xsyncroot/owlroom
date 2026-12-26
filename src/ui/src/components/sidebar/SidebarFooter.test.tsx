// @vitest-environment happy-dom

import { afterEach, beforeEach, expect, it, vi } from "vitest";
import i18n from "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import { cleanupUi, renderUi } from "../ui/test-render";
import { SidebarFooter } from "./SidebarFooter";

const share = vi.hoisted(() => vi.fn(async () => true));
vi.mock("./workspaceActions", () => ({ shareThisMachine: share }));

const openModal = vi.fn();
const openSettings = vi.fn();
const LANGUAGES = ["en", "de", "es", "fr", "ja", "pt-BR", "zh-CN"];

beforeEach(async () => {
  await i18n.loadNamespaces(["sidebar", "settings"]);
  useAppStore.setState({ openModal, openSettings, localServerRunning: false });
});
afterEach(async () => {
  await cleanupUi();
  vi.clearAllMocks();
  useAppStore.setState({ localServerRunning: false });
});

const show = async () => {
  const { container } = await renderUi(<SidebarFooter />);
  const buttons = [...container.querySelectorAll("button")];
  const words = () => buttons.map((button) => button.textContent);
  const press = async (word: string) => {
    buttons.find((button) => button.textContent === word)!.click();
    await vi.waitFor(() => expect(openModal.mock.calls.length + openSettings.mock.calls.length).toBe(1));
    return openModal.mock.lastCall?.[0];
  };
  return { buttons, words, press };
};

it("says in a word what each button does", async () => {
  const { buttons, words } = await show();
  expect(words()).toEqual(["Add project", "Settings", "Connect", "Share", "Usage", "Help"]);
  // More of it in the tooltip, and each has its own picture.
  expect(buttons.every((button) => button.title || button.dataset.tooltip)).toBe(true);
  const icons = buttons.map((button) => button.querySelector("svg")?.getAttribute("data-icon"));
  expect(icons).toEqual(["add", "settings", "connect", "remote", "usage", "help"]);
});

it.each([
  ["Add project", "addRepo"],
  ["Connect", "addRemote"],
  ["Share", "share"],
  ["Usage", "usage"],
])("%s opens its window", async (word, modal) => {
  expect(await (await show()).press(word)).toBe(modal);
});

it("says while this computer is shared, not only with a colour", async () => {
  useAppStore.setState({ localServerRunning: true });
  const { words, press } = await show();
  expect(words()).toContain("Sharing");
  expect(words()).not.toContain("Share");
  expect(await press("Sharing")).toBe("share");
});

it("has a short word in every language", async () => {
  for (const language of LANGUAGES) {
    const { default: texts } = await import(`../../locales/${language}/sidebar.json`);
    const row = [texts.footer_connect, texts.footer_sharing, texts.usage_button, texts.footer_help] as string[];
    expect(row.every(Boolean), language).toBe(true);
    expect(row.join("").length, language).toBeLessThanOrEqual(36);
  }
});
