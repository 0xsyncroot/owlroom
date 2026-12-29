// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { Conversation, RewindPoint } from "../../types/claudeConversation";
import type { Workspace } from "../../types/workspace";
import { makeEntry } from "../claude-session/testing";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { ResumeModal } from "./ResumeModal";
import { RewindModal } from "./RewindModal";
import { conversationsWith, openSessionTool } from "./sessionTools";

const host = vi.hoisted(() => ({
  talks: vi.fn(),
  points: vi.fn(),
  rewind: vi.fn(),
  open: vi.fn(),
  run: vi.fn(),
  off: { why: null as string | null },
}));
vi.mock("../../services/tauri/claudeConversations", () => ({
  listClaudeConversations: host.talks,
  listRewindPoints: host.points,
  rewindClaudeSession: host.rewind,
}));
vi.mock("../sessions/sessionActions", () => ({ openSession: host.open }));
vi.mock("../right-sidebar/overview/useClaudeCommand", () => ({
  useClaudeCommand: () => ({ off: host.off.why, run: host.run }),
}));

const HOUR = 3_600_000;
const talk = (id: string, title: string, over: Partial<Conversation> = {}): Conversation => ({
  id,
  title,
  changed_ms: Date.now() - 2 * HOUR,
  ...over,
});
const point = (id: string, text: string): RewindPoint => ({ id, text, at_ms: Date.now() - HOUR });
const dialog = () => document.querySelector('[role="dialog"]');
const text = () => dialog()?.textContent ?? "";
const button = (name: string) => {
  const found = [...document.querySelectorAll("button")].find((b) => b.textContent?.startsWith(name));
  if (!found) throw new Error(`no ${name} in: ${text()}`);
  return found;
};
const press = (name: string) => actUi(async () => button(name).click());
const key = (name: string) =>
  actUi(() => {
    document.activeElement?.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true }));
  });
const show = async (tool: "resume" | "rewind") => {
  openSessionTool(tool, { sessionId: "s1", workspaceId: "w1" });
  await renderUi(tool === "resume" ? <ResumeModal /> : <RewindModal />);
  await actUi(async () => {});
};

beforeEach(() => {
  for (const one of [host.talks, host.points, host.rewind, host.open, host.run]) one.mockReset();
  host.off.why = null;
  useAppStore.setState({
    activeModal: null,
    chatDrafts: {},
    claudeViews: {},
    claudeSessions: { s1: makeEntry({ chat_session_id: "s1", workspace_id: "w1" }) },
    workspaces: [{ id: "w1", repository_id: "r1", worktree_path: "/home/me/shop" } as Workspace],
  });
});
afterEach(cleanupUi);

describe("the earlier conversations", () => {
  const all = [
    talk("a1", "Fix the prices", { began_with: "the sale price is wrong" }),
    talk("b2", "Write the help page"),
  ];

  it("are found by words of the title and of the first message", () => {
    const ids = (query: string) => conversationsWith(all, query).map((one) => one.id);
    expect(ids("")).toEqual(["a1", "b2"]);
    expect(ids("  PRICE wrong ")).toEqual(["a1"]);
    expect(ids("price page")).toEqual([]);
  });

  it("go on in this session with a click", async () => {
    host.talks.mockResolvedValue({ found: all, has_more: false });
    await show("resume");
    expect(text()).toContain("/home/me/shop");
    expect(text()).toContain("the sale price is wrong");
    expect(text()).toContain("2 hours ago");
    await press("Fix the prices");
    expect(host.run).toHaveBeenCalledWith("/resume a1");
    expect(useAppStore.getState().activeModal).toBeNull();
  });

  it("open where they run already", async () => {
    const there = { session_id: "s7", workspace_id: "w7" };
    host.talks.mockResolvedValue({ found: [talk("a1", "Fix the prices", { open_in: there })], has_more: true });
    host.off.why = "Possible once Claude is done.";
    await show("resume");
    expect(text()).toContain("Open in another session");
    expect(text()).toContain("Possible once Claude is done.");
    await press("Fix the prices");
    expect(host.open).toHaveBeenCalledWith("w7", "s7");
    expect(host.run).not.toHaveBeenCalled();
  });

  it("can be reached with the arrow keys", async () => {
    host.talks.mockResolvedValue({ found: all, has_more: false });
    await show("resume");
    await key("ArrowDown");
    await key("ArrowDown");
    expect(document.activeElement?.textContent).toContain("Write the help page");
  });

  it("say when there are none, or why not", async () => {
    host.talks.mockResolvedValue({ found: [], has_more: false });
    await show("resume");
    expect(text()).toContain("There is no earlier conversation in this folder.");
    host.talks.mockRejectedValue("no such folder");
    await press("Reload");
    await show("resume");
    expect(text()).toContain("no such folder");
  });
});

describe("going back", () => {
  const points = [point("3:0:c", "Now the footer"), point("2:0:b", "Make it blue"), point("1:0:a", "Hi")];
  const checked = () => document.querySelector('[role="radio"][aria-checked="true"]')?.textContent;
  const gone = () => document.querySelectorAll('[data-gone="true"]').length;

  beforeEach(() => host.points.mockResolvedValue({ found: points, has_more: false }));

  it("gives the chosen message back and leaves the files alone", async () => {
    host.rewind.mockResolvedValue({ text: "Make it blue" });
    await show("rewind");
    expect(checked()).toContain("Now the footer");
    expect(text()).toContain("Your files stay as they are now.");
    await press("Make it blue");
    expect(gone()).toBe(1);
    await press("Go back");
    expect(host.rewind).toHaveBeenCalledWith("s1", "2:0:b", "talk");
    expect(useAppStore.getState().chatDrafts.s1).toBe("Make it blue");
    expect(useAppStore.getState().activeModal).toBeNull();
    expect(host.open).toHaveBeenCalledWith("w1", "s1");
  });

  it("says what happens to the files before they go back", async () => {
    host.rewind.mockResolvedValue({ text: "" });
    await show("rewind");
    await key("ArrowDown");
    await press("Files");
    expect(text()).toContain("later changes to them are lost");
    expect(gone()).toBe(0);
    await press("Go back");
    expect(host.rewind).toHaveBeenCalledWith("s1", "2:0:b", "files");
    expect(useAppStore.getState().chatDrafts.s1).toBeUndefined();
  });

  it("stays open and says why when Claude did not", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    host.rewind.mockRejectedValue("Claude changed no files since this message.");
    await show("rewind");
    await press("Go back");
    expect(document.querySelector('[role="alert"]')?.textContent).toBe(
      "Claude changed no files since this message.",
    );
    expect(button("Go back").disabled).toBe(false);
    await press("Choose in the terminal");
    expect(host.run).toHaveBeenCalledWith("/rewind");
  });

  it("waits until Claude is done", async () => {
    host.off.why = "Possible once Claude is done.";
    await show("rewind");
    expect(button("Go back").disabled).toBe(true);
    expect(text()).toContain("Possible once Claude is done.");
  });
});
