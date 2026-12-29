// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../../i18n";
import { useAppStore } from "../../../stores/useAppStore";
import type { DocumentsAvailability } from "../../../types/documents";
import { actUi, cleanupUi, renderUi } from "../../ui/test-render";
import { DocumentsLibrary } from "./DocumentsLibrary";

const mocks = vi.hoisted(() => ({ platform: vi.fn(), openUrl: vi.fn(), ask: vi.fn() }));
vi.mock("../../../hotkeys/platform", async (original) => ({
  ...(await original<typeof import("../../../hotkeys/platform")>()),
  getHotkeyPlatform: mocks.platform,
}));
vi.mock("../../../services/tauri/shell", () => ({ openUrl: mocks.openUrl }));

const show = async (over: Partial<DocumentsAvailability>) => {
  useAppStore.setState({
    documentsAvailability: { available: false, reason: "webrtc_not_disabled", ...over },
    loadDocumentsAvailability: mocks.ask,
    openDocument: null,
  });
  const { container } = await renderUi(<DocumentsLibrary />);
  return container;
};

const download = (page: HTMLElement) =>
  [...page.querySelectorAll("button")].find((b) => b.textContent === "Get it from Microsoft");

beforeEach(() => {
  mocks.platform.mockReset().mockReturnValue("windows");
  mocks.openUrl.mockReset().mockResolvedValue(undefined);
  mocks.ask.mockReset().mockResolvedValue(undefined);
});
afterEach(cleanupUi);

describe("the artifacts page of a computer that can't show them", () => {
  it("says which WebView2 there is and which it takes", async () => {
    const page = await show({ webviewVersion: "140.0.3485.66" });
    expect(page.textContent).toContain("Artifacts need Microsoft Edge WebView2 152 or newer.");
    expect(page.textContent).toContain("This computer has version 140.0.3485.66.");
    await actUi(() => download(page)!.click());
    expect(mocks.openUrl.mock.calls[0][0]).toMatch(/^https:\/\/developer\.microsoft\.com\//);
    expect(mocks.ask).not.toHaveBeenCalled();
  });

  it("only asks for a restart once the new one is there", async () => {
    const page = await show({ webviewVersion: "159.0.4402.78", restartHelps: true });
    expect(page.textContent).toContain("Restart Owlroom to use artifacts");
    expect(download(page)).toBeUndefined();
  });

  it("asks again when it was too early", async () => {
    const page = await show({ reason: "not_initialized" });
    expect(page.textContent).toContain("Artifacts are getting ready");
    expect(mocks.ask).toHaveBeenCalledTimes(1);
  });

  it("names no part of Windows elsewhere", async () => {
    mocks.platform.mockReturnValue("mac");
    expect((await show({})).textContent).not.toContain("WebView2");
  });
});
