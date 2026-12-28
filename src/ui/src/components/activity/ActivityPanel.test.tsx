// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { Activity, ActivityAdded } from "../../types/claudeActivity";
import type { ChatSession } from "../../types/chat";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { ActivityPanel } from "./ActivityPanel";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args: Record<string, unknown>) => Promise<unknown>>(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: host.invoke,
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, on: (event: { payload: unknown }) => void) => {
    host.listeners.set(name, on);
    return () => host.listeners.delete(name);
  },
}));

const NOON = new Date(2026, 5, 3, 12, 5).getTime();

function entry(n: number, over: Partial<Activity> = {}): Activity {
  return {
    id: String(n),
    chat_session_id: "lead",
    session_name: "Billing",
    at_ms: NOON + n * 60_000,
    who: { name: "Mai", role: "BA", color: 2, from_host: false },
    kind: "message",
    text: `text ${n}`,
    detail: null,
    prompt_id: null,
    ...over,
  };
}

const session = (over: Partial<ChatSession>) => over as ChatSession;
let container: HTMLElement;
const close = vi.fn();
const show = async (sessionId = "lead") => {
  ({ container } = await renderUi(
    <ActivityPanel id="p" sessionId={sessionId} latest={null} takeFocus={false} onClose={close} />,
  ));
};
const rows = () => [...container.querySelectorAll<HTMLElement>("li[data-kind]")];
const tell = (payload: ActivityAdded) =>
  actUi(() => host.listeners.get("claude-session-activity")?.({ payload }));

beforeEach(() => {
  host.invoke.mockReset();
  close.mockReset();
  useAppStore.setState({
    sessionsByWorkspace: {
      w1: [
        session({ id: "lead", workspace_id: "w1", is_lead: true }),
        session({ id: "child", workspace_id: "w1", parent_session_id: "lead" }),
      ],
    },
    claudePlaceAsked: null,
    claudeActivityViews: {},
  });
});
afterEach(cleanupUi);

describe("ActivityPanel", () => {
  it("says who was asked, and finds what somebody was asked", async () => {
    host.invoke.mockResolvedValue({
      more: false,
      entries: [
        entry(1, {
          kind: "tag",
          text: "@Lan which rate?",
          detail: "Lan, Hung",
          who: { name: "Claude", role: "", color: null, from_host: false },
        }),
        entry(2, { kind: "tag", text: "@Hung look", detail: "Hung" }),
        entry(3),
      ],
    });
    await show();
    const texts = () => rows().map((row) => row.textContent);
    expect(texts()[2]).toContain("Claudeasked Lan, Hung");
    expect(texts()[1]).toContain("Mai - BAtagged Hung");
    const select = container.querySelector("select")!;
    expect([...select.options].map((o) => o.textContent)).toEqual([
      "Everybody",
      "Claude",
      "Hung",
      "Lan",
      "Mai - BA",
    ]);
    await actUi(() => {
      select.value = "Lan\n";
      select.dispatchEvent(new Event("change", { bubbles: true }));
    });
    expect(texts()).toHaveLength(1);
  });

  it("says who did what, with the question an answer belongs to", async () => {
    host.invoke.mockResolvedValue({
      more: false,
      entries: [
        entry(1, { kind: "answer", text: "Keep it", detail: "Drop the old table?" }),
        entry(2, {
          kind: "denied",
          text: "Bash: rm -r build",
          who: { name: "Minh", role: "Dev", color: 0, from_host: true },
        }),
        entry(3, { who: null }),
        entry(4, { kind: "from_a_newer_host", text: "Something new" }),
      ],
    });
    await show();
    const texts = rows().map((row) => row.textContent);
    expect(texts[3]).toContain("Mai - BA");
    expect(texts[3]).toContain("answered Claude");
    expect(texts[3]).toContain("Drop the old table?");
    expect(texts[3]).toContain("Keep it");
    expect(texts[2]).toContain("deniedat this computer");
    expect(texts[1]).toContain("Unknown");
    expect(texts[0]).toContain("Something new");
  });

  it("tells two people with the same name apart by their pairing", async () => {
    const [one, other] = ["a1b2c3d4add0", "0f9e8d7c6b5a"];
    host.invoke.mockResolvedValue({
      more: false,
      entries: [entry(1, { pairing: one }), entry(2, { pairing: other }), entry(3)],
    });
    await show();
    await tell({
      chat_session_id: "lead",
      entry: entry(4, { kind: "plan_approved", text: "Tax", pairing: one }),
    });
    const codes = () =>
      rows().map((row) => row.querySelector('[title^="Pairing"]')?.textContent ?? null);
    expect(codes()).toEqual(["a1b2c3d4", null, "0f9e8d7c", "a1b2c3d4"]);
    expect(rows()[0].querySelector('[title^="Pairing"]')?.getAttribute("title")).toContain(one);

    const found = async (query: string) => {
      await actUi(() => useAppStore.getState().updateActivityView("lead", { query }));
      return rows().length;
    };
    expect(await found("A1B2C3D4")).toBe(2);
    expect(await found(other)).toBe(1);
    // Parts of a code are in many others.
    expect(await found("add")).toBe(0);
  });

  it("has the sessions that a lead opened, until somebody leaves them out", async () => {
    host.invoke.mockResolvedValue({
      more: false,
      entries: [entry(1), entry(2, { chat_session_id: "child", session_name: "Mail queue" })],
    });
    await show();
    expect(host.invoke.mock.lastCall).toEqual([
      "list_claude_session_activity",
      { chatSessionId: "lead", withChildren: true, before: undefined, limit: 200 },
    ]);
    expect(rows()[0].textContent).toContain("Mail queue");
    await tell({
      chat_session_id: "child",
      entry: entry(3, { chat_session_id: "child", text: "live" }),
    });
    await tell({ chat_session_id: "other", entry: entry(4, { text: "not ours" }) });
    expect(rows().map((r) => r.querySelector("p")?.textContent)).toEqual([
      "live",
      "text 2",
      "text 1",
    ]);
    await actUi(() => container.querySelector<HTMLElement>('[role="switch"]')?.click());
    expect(host.invoke.mock.lastCall?.[1].withChildren).toBe(false);
  });

  it("shows only the decisions, and goes to the place of one in the chat", async () => {
    host.invoke.mockResolvedValue({
      more: false,
      entries: [entry(1), entry(2, { kind: "plan_approved", text: "", prompt_id: "e9" })],
    });
    await show();
    await actUi(() =>
      [...container.querySelectorAll<HTMLElement>('[role="radio"]')]
        .find((option) => option.textContent === "Decisions")
        ?.click(),
    );
    expect(rows()).toHaveLength(1);
    expect(rows()[0].textContent).toContain("approved the plan");
    await actUi(() => rows()[0].click());
    expect(useAppStore.getState().claudePlaceAsked).toEqual({
      sessionId: "lead",
      message: { promptId: "e9", text: "", atMs: entry(2).at_ms },
    });
    // It lies over the chat that it just sent the person to.
    expect(close).toHaveBeenCalledOnce();
  });

  it("shows a message without an id of its place too", async () => {
    host.invoke.mockResolvedValue({ more: false, entries: [entry(1), entry(2, { kind: "joined" })] });
    await show();
    await actUi(() => rows()[0].click());
    expect(close).not.toHaveBeenCalled();
    await actUi(() => rows()[1].click());
    expect(useAppStore.getState().claudePlaceAsked).toEqual({
      sessionId: "lead",
      message: { promptId: null, text: "text 1", atMs: entry(1).at_ms },
    });
  });

  it("opens again as it was left, for each session on its own", async () => {
    host.invoke.mockResolvedValue({
      more: false,
      entries: [entry(1), entry(2, { kind: "allowed", text: "Bash: ls" })],
    });
    useAppStore.getState().updateActivityView("lead", { query: "bash", filter: "decisions" });
    await show();
    expect(container.querySelector<HTMLInputElement>("input")?.value).toBe("bash");
    expect(rows()).toHaveLength(1);
    await cleanupUi();
    await show("child");
    expect(container.querySelector<HTMLInputElement>("input")?.value).toBe("");
    expect(rows()).toHaveLength(2);
  });

  it("has no way to change or remove an entry", async () => {
    host.invoke.mockResolvedValue({ more: false, entries: [entry(1, { prompt_id: "e1" })] });
    await show();
    const names = [...rows()[0].querySelectorAll("button")].map((b) => b.getAttribute("aria-label"));
    expect(names).toEqual(["Show in chat", "Copy message"]);
  });

  it("begins with the newest, and asks for older ones at its end", async () => {
    let height = 0;
    const size = (of: "clientHeight" | "scrollHeight", px: () => number) =>
      vi.spyOn(HTMLElement.prototype, of, "get").mockImplementation(px);
    const sizes = [size("clientHeight", () => 400), size("scrollHeight", () => height)];
    host.invoke.mockResolvedValue({ more: true, entries: [entry(8), entry(9)] });
    height = 2000;
    await show();
    expect(rows().map((r) => r.querySelector("p")?.textContent)).toEqual(["text 9", "text 8"]);
    const scroller = container.querySelector<HTMLElement>('[role="group"]')!;
    expect(scroller.scrollTop).toBe(0);
    expect(host.invoke).toHaveBeenCalledTimes(1);

    host.invoke.mockResolvedValue({ more: false, entries: [entry(7)] });
    await actUi(() => {
      scroller.scrollTop = 1500;
      scroller.dispatchEvent(new Event("scroll"));
    });
    expect(host.invoke.mock.lastCall?.[1].before).toBe("8");
    expect(rows().at(-1)?.querySelector("p")?.textContent).toBe("text 7");
    expect(scroller.scrollTop).toBe(1500);
    sizes.forEach((spy) => spy.mockRestore());
  });
});
