import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../i18n";
import { getAppSetting } from "../services/tauri";
import { applySavedLanguage, LANGUAGE_WAIT_MS } from "./savedLanguage";

vi.mock("../services/tauri", () => ({ getAppSetting: vi.fn() }));

const saved = vi.mocked(getAppSetting);

beforeEach(() => {
  vi.spyOn(console, "error").mockImplementation(() => {});
});

afterEach(async () => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  await i18n.changeLanguage("en");
});

describe("applySavedLanguage", () => {
  it("has the texts of the saved language when it is done", async () => {
    expect(i18n.hasResourceBundle("de", "common")).toBe(false);
    // Only so that a busy machine doesn't compile it during the wait.
    await import("../locales/de");
    saved.mockResolvedValue("de");
    await applySavedLanguage();
    expect(i18n.language).toBe("de");
    expect(i18n.t("common:cancel")).toBe("Abbrechen");
  });

  it.each([null, "en", "xx"])("stays in English for %s", async (value) => {
    saved.mockResolvedValue(value);
    await applySavedLanguage();
    expect(i18n.language).toBe("en");
  });

  it("goes on in English when the setting can't be read", async () => {
    saved.mockRejectedValue(new Error("no database"));
    await applySavedLanguage();
    expect(i18n.language).toBe("en");
  });

  it("stops waiting for a setting that never comes", async () => {
    vi.useFakeTimers();
    saved.mockReturnValue(new Promise(() => {}));
    let done = false;
    void applySavedLanguage().then(() => (done = true));
    await vi.advanceTimersByTimeAsync(LANGUAGE_WAIT_MS - 1);
    expect(done).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(done).toBe(true);
  });
});

describe("the texts of another language", () => {
  it("are all there once the language has changed", async () => {
    const seen: string[] = [];
    const note = () => seen.push(i18n.t("chat:message_copy"));
    i18n.on("languageChanged", note);
    await i18n.changeLanguage("fr");
    i18n.off("languageChanged", note);
    expect(seen).toEqual([i18n.getFixedT("fr", "chat")("message_copy")]);
    expect(seen[0]).not.toBe(i18n.getFixedT("en", "chat")("message_copy"));
  });

  it("fall back to English where the language has none", async () => {
    await i18n.changeLanguage("es");
    expect(Object.keys(i18n.getResourceBundle("es", "documents") ?? {})).toEqual([]);
    const key = Object.keys(i18n.getResourceBundle("en", "documents")).find(
      (k) => typeof i18n.getResourceBundle("en", "documents")[k] === "string",
    )!;
    expect(i18n.t(`documents:${key}` as "common:cancel")).toBe(
      i18n.getResourceBundle("en", "documents")[key],
    );
  });
});
