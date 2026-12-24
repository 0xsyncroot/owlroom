// @vitest-environment happy-dom
import { useCallback, useRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeChatEntry } from "../../types/claudeChat";
import type { Turn } from "../claude-chat/turns";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { useClaudePlace } from "./useClaudePlace";

const loadOlderEntries = vi.hoisted(() => vi.fn<(id: string) => Promise<void>>());
vi.mock("../claude-chat/followClaudeChat", () => ({ loadOlderEntries }));

const T = 1_000_000;
const turn = (id: string, at_ms: number, prompt_id: string | null = null) => {
  const entry: ClaudeChatEntry = {
    kind: "prompt", id, at_ms, text: `text ${id}`, images: 0, sender: null, prompt_id,
  };
  return { id: `t-${id}`, entries: [entry] } as unknown as Turn;
};
const hold = vi.fn();
const toEnd = vi.fn();

function Chat({ turns, hasMore }: { turns: Turn[]; hasMore: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const keep = useCallback((element: Element) => hold(element), []);
  useClaudePlace({
    sessionId: "s1",
    chat: { status: "ready", hasMore },
    turns,
    scrollerRef: box,
    columnRef: box,
    hold: keep,
    toEnd,
  });
  return (
    <div ref={box}>
      {turns.map((t) => (
        <div key={t.id} data-turn={t.id}>
          {t.entries.map((e) => "text" in e && <p key={e.id}>{e.text.replace(/\*/g, "")}</p>)}
        </div>
      ))}
    </div>
  );
}

const askFor = (promptId: string | null, text: string) =>
  actUi(() =>
    useAppStore.getState().askForClaudePlace({
      sessionId: "s1",
      message: { promptId, text, atMs: T },
    }),
  );
const shown = () => hold.mock.lastCall?.[0].getAttribute("data-turn");
const asked = () => useAppStore.getState().claudePlaceAsked;

beforeEach(() => {
  hold.mockReset();
  toEnd.mockReset();
  loadOlderEntries.mockReset().mockResolvedValue(undefined);
  useAppStore.setState({ claudePlaceAsked: null, toasts: [] });
});
afterEach(cleanupUi);

describe("useClaudePlace for a tag", () => {
  const says = (id: string, text: string): ClaudeChatEntry => ({ kind: "text", id, at_ms: T, text });
  const ask = (tag: string) =>
    actUi(() => useAppStore.getState().askForClaudePlace({ sessionId: "s1", tag }));

  it("goes to the newest line with it, not to the top of a long turn", async () => {
    const long = {
      id: "t-long",
      entries: [says("1", "+Mai which rate?"), says("2", "Done."), says("3", "+Mai **which** rate?")],
    } as unknown as Turn;
    await renderUi(<Chat turns={[turn("a", T), long]} hasMore />);
    await ask("@Mai which rate?");
    const line = hold.mock.lastCall?.[0] as HTMLElement;
    expect(line.tagName).toBe("P");
    expect(line).toBe(line.parentElement!.lastElementChild);
    expect(asked()).toBeNull();
    expect(loadOlderEntries).not.toHaveBeenCalled();
  });

  it("goes to the end for a question that waits there", async () => {
    await renderUi(<Chat turns={[turn("a", T)]} hasMore />);
    await ask("Which database?");
    expect(toEnd).toHaveBeenCalledOnce();
    expect(asked()).toBeNull();
  });
});

describe("useClaudePlace for a message from the history", () => {
  it("gets older entries until the message with Claude's id is there", async () => {
    const newest = turn("b", T + 60_000, "p2");
    const { rerender } = await renderUi(<Chat turns={[newest]} hasMore />);
    await askFor("p1", "text a");
    // Once, not over and over while nothing new comes.
    expect(loadOlderEntries).toHaveBeenCalledTimes(1);
    expect(hold).not.toHaveBeenCalled();
    await rerender(<Chat turns={[turn("a", T, "p1"), newest]} hasMore={false} />);
    await vi.waitFor(() => expect(shown()).toBe("t-a"));
    expect(asked()).toBeNull();
  });

  it("finds one without an id by its text", async () => {
    await renderUi(<Chat turns={[turn("a", T + 5_000)]} hasMore={false} />);
    await askFor(null, "text a");
    expect(shown()).toBe("t-a");
  });

  it("only leaves the session open when the message isn't there, or the way to it failed", async () => {
    const { rerender } = await renderUi(<Chat turns={[turn("a", T)]} hasMore={false} />);
    await askFor("p9", "something else");
    expect(asked()).toBeNull();
    vi.spyOn(console, "error").mockImplementation(() => {});
    loadOlderEntries.mockRejectedValue(new Error("offline"));
    await rerender(<Chat turns={[turn("b", T + 60_000)]} hasMore />);
    await askFor("p9", "something else");
    expect(asked()).toBeNull();
    expect(loadOlderEntries).toHaveBeenCalledTimes(1);
    expect(useAppStore.getState().toasts).toEqual([]);
  });
});
