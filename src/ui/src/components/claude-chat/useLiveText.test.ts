// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore } from "../../stores/useAppStore";
import { EMPTY_CHAT } from "./chatState";
import { pauseAfter, subscribeLiveText } from "./useLiveText";

const say = (text: string) =>
  useAppStore.setState({
    claudeChats: { s1: { ...EMPTY_CHAT, live: { message_id: "m1", text } } },
  });

describe("live text", () => {
  let stop = () => {};
  beforeEach(() => say(""));
  afterEach(() => {
    stop();
    vi.restoreAllMocks();
  });

  it("leaves the computer three quarters of the time", () => {
    expect(pauseAfter(5)).toBe(80);
    expect(pauseAfter(100)).toBe(300);
    expect(pauseAfter(5000)).toBe(1000);
  });

  it("shows new text at once and joins what comes while it draws", () => {
    const draw = vi.fn();
    stop = subscribeLiveText("s1", draw);
    say("One");
    expect(draw).toHaveBeenCalledTimes(1);
    say("One two");
    say("One two three");
    expect(draw).toHaveBeenCalledTimes(1);
  });

  it("shows the rest well within a second", async () => {
    const draw = vi.fn();
    stop = subscribeLiveText("s1", draw);
    say("One");
    say("One two");
    await vi.waitFor(() => expect(draw).toHaveBeenCalledTimes(2), { timeout: 800, interval: 5 });
  });

  it("draws nothing in a hidden window, and the text when it is back", () => {
    const seen = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    const draw = vi.fn();
    stop = subscribeLiveText("s1", draw);
    say("One");
    expect(draw).not.toHaveBeenCalled();
    seen.mockReturnValue("visible");
    document.dispatchEvent(new Event("visibilitychange"));
    expect(draw).toHaveBeenCalledTimes(1);
  });

  it("is silent after the end", () => {
    const draw = vi.fn();
    subscribeLiveText("s1", draw)();
    say("One");
    expect(draw).not.toHaveBeenCalled();
  });
});
