// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeInstructions, ClaudeNote, InstructionFile } from "../../types/claudeNotes";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { InstructionsModal } from "./InstructionsModal";
import { MemoryModal } from "./MemoryModal";
import { ago, changedOnes, INSTRUCTIONS_MODAL, MEMORY_MODAL } from "./notesModel";

const host = vi.hoisted(() => ({ get: vi.fn(), save: vi.fn(), notes: vi.fn(), open: vi.fn() }));
vi.mock("../../services/tauri/claudeNotes", () => ({
  getClaudeInstructions: host.get,
  saveClaudeInstructions: host.save,
  listClaudeNotes: host.notes,
}));
vi.mock("../sessions/sessionActions", () => ({ openSession: host.open }));

const file = (path: string, text: string, over: Partial<InstructionFile> = {}): InstructionFile => ({
  path,
  text,
  stamp: text ? `of ${text}` : null,
  read_only: false,
  ...over,
});
const files = (over: Partial<ClaudeInstructions> = {}): ClaudeInstructions => ({
  project: file("/home/me/shop/CLAUDE.md", "Use bun."),
  local: file("/home/me/shop/CLAUDE.local.md", ""),
  user: file("/home/me/.claude/CLAUDE.md", "Be brief."),
  ...over,
});
const note = (title: string, over: Partial<ClaudeNote> = {}): ClaudeNote => ({
  path: `/m/${title}.md`,
  title,
  text: `About ${title}`,
  saved_ms: Date.now() - 8 * 60_000,
  is_index: false,
  cut: false,
  ...over,
});

const store = () => useAppStore.getState();
const button = (text: string) =>
  [...document.querySelectorAll<HTMLElement>("button")].find((b) =>
    (b.getAttribute("aria-label") ?? b.textContent)?.includes(text),
  );
const press = (text: string) => actUi(() => button(text)?.click());
const box = () => document.querySelector("textarea");
const write = (text: string) =>
  actUi(() => {
    const area = box();
    if (!area) throw new Error("no box");
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")?.set?.call(area, text);
    area.dispatchEvent(new Event("input", { bubbles: true }));
  });
const escape = () =>
  actUi(() => window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })));

const show = async (which: string) => {
  store().openModal(which, {
    sessionId: "s1",
    workspaceId: "w1",
    project: "shop",
    folder: "/home/me/shop",
  });
  await renderUi(which === MEMORY_MODAL ? <MemoryModal /> : <InstructionsModal />);
  await actUi(async () => {});
};

beforeEach(() => {
  vi.clearAllMocks();
  host.get.mockResolvedValue(files());
  useAppStore.setState({ activeModal: null, chatDrafts: {}, claudeSessions: {} });
});
afterEach(cleanupUi);

describe("instructions", () => {
  it("shows whose they are and which file it is", async () => {
    await show(INSTRUCTIONS_MODAL);
    expect(document.body.textContent).toContain("Instructions for shop");
    expect(box()?.value).toBe("Use bun.");
    expect(document.body.textContent).toContain("Shared with teammates once committed.");
    await press("Only me");
    expect(box()?.value).toBe("");
    expect(document.body.textContent).toContain("CLAUDE.local.md");
    await press("Personal instructions");
    expect(box()?.value).toBe("Be brief.");
    expect(document.body.textContent).toContain("~/.claude/CLAUDE.md");
    await press("Project instructions");
    expect(box()?.value).toBe("Use bun.");
    await press("Done");
    expect(store().activeModal).toBeNull();
    expect(host.save).not.toHaveBeenCalled();
  });

  it("saves every text that was changed, and closes", async () => {
    host.save.mockImplementation(async (_, whose, text) => file(whose, text));
    await show(INSTRUCTIONS_MODAL);
    await write("Use bun!");
    await press("Only me");
    await write("My port is 3000.");
    await press("Save");
    expect(host.save.mock.calls).toEqual([
      ["s1", "project", "Use bun!", "of Use bun."],
      ["s1", "local", "My port is 3000.", null],
    ]);
    expect(store().activeModal).toBeNull();
  });

  it("keeps what was written until it is saved or discarded", async () => {
    await show(INSTRUCTIONS_MODAL);
    await write("Use bun!");
    await escape();
    await press("Close");
    expect(store().activeModal).toBe(INSTRUCTIONS_MODAL);
    expect(box()?.value).toBe("Use bun!");
    await press("Discard changes");
    expect(store().activeModal).toBeNull();
    expect(host.save).not.toHaveBeenCalled();
  });

  it("does not write over what somebody else wrote", async () => {
    host.save.mockRejectedValue("The file was changed meanwhile");
    await show(INSTRUCTIONS_MODAL);
    await write("Use bun!");
    await press("Save");
    expect(store().activeModal).toBe(INSTRUCTIONS_MODAL);
    expect(document.querySelector('[role="alert"]')?.textContent).toContain("nothing was saved");
    expect(box()?.value).toBe("Use bun!");
    host.get.mockResolvedValue(files({ project: file("/home/me/shop/CLAUDE.md", "Use make.") }));
    await press("Drop mine and show the new text");
    expect(box()?.value).toBe("Use make.");
    expect(document.querySelector('[role="alert"]')).toBeNull();
  });

  it("can only be read when it is no text", async () => {
    const project = file("/home/me/shop/CLAUDE.md", "caf\ufffd", { read_only: true });
    host.get.mockResolvedValue(files({ project }));
    await show(INSTRUCTIONS_MODAL);
    expect(box()?.readOnly).toBe(true);
    expect(document.body.textContent).toContain("This file can only be read here.");
  });

  it("says why it has nothing to show", async () => {
    host.get.mockRejectedValue("Unknown method: get_claude_instructions");
    await show(INSTRUCTIONS_MODAL);
    expect(document.querySelector('[role="alert"]')?.textContent).toContain("Update Owlroom there");
    expect(box()).toBeNull();
    await press("Done");
    expect(store().activeModal).toBeNull();
  });
});

describe("memory", () => {
  const index = note("MEMORY", { is_index: true });

  it("lists the notes and shows the one that is chosen", async () => {
    host.notes.mockResolvedValue({ folder: "/m", notes: [note("ports"), note("style"), index] });
    await show(MEMORY_MODAL);
    const list = [...document.querySelectorAll("nav button")].map((b) => b.textContent);
    expect(list).toEqual(["ports", "style", "List of notes"]);
    const shown = () => document.querySelector("article")?.textContent;
    expect(shown()).toContain("About ports");
    expect(shown()).toContain("/m/ports.md");
    expect(shown()).toContain("Saved 8 minutes ago");
    await press("style");
    expect(shown()).toContain("About style");
    expect(document.querySelector('nav [aria-current="true"]')?.textContent).toBe("style");
  });

  it("starts a message to Claude about the note", async () => {
    host.notes.mockResolvedValue({ folder: "/m", notes: [note("ports")] });
    await show(MEMORY_MODAL);
    await press("Ask Claude to edit");
    expect(store().activeModal).toBeNull();
    expect(store().chatDrafts.s1).toContain("/m/ports.md");
    expect(host.open).toHaveBeenCalledWith("w1", "s1");
  });

  it("says that there is none, or why they can't be read", async () => {
    host.notes.mockResolvedValue({ folder: "/m", notes: [] });
    await show(MEMORY_MODAL);
    expect(document.body.textContent).toContain("Claude has saved nothing about this project yet.");
    await cleanupUi();
    host.notes.mockRejectedValue("no such session");
    await show(MEMORY_MODAL);
    expect(document.querySelector('[role="alert"]')?.textContent).toBe("no such session");
  });
});

describe("what the dialogs know", () => {
  it("tells which texts are different", () => {
    const drafts = { project: "Use bun.", local: "x", user: "" };
    expect(changedOnes(files(), drafts)).toEqual(["local", "user"]);
    expect(changedOnes(files({ local: null, user: null }), drafts)).toEqual([]);
  });

  it("says a time in the language of the app", () => {
    const now = 1_000 * 86_400_000;
    const at = (seconds: number, locale = "en") => ago(now - seconds * 1000, now, locale);
    expect(at(-5)).toBe("now");
    expect(at(59)).toBe("now");
    expect(at(480)).toBe("8 minutes ago");
    expect(at(86_400)).toBe("yesterday");
    expect(at(480, "de")).toBe("vor 8 Minuten");
  });
});
