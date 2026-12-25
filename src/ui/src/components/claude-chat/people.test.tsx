// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeChatEntry } from "../../types/claudeChat";
import type { TeamMember } from "../../types/claudeTeam";
import { makeEntry } from "../claude-session/testing";
import { sendClaudePrompt } from "../claude-session/sendClaudePrompt";
import { EMPTY_CHAT } from "./chatState";
import { ClaudeChatView } from "./ClaudeChatView";
import { matchPeople } from "./PeopleOptions";
import { stillPending } from "./pendingPrompts";
import { prompt, text } from "./testing";

const calls = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: calls.invoke,
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: async () => () => {} }),
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const person = (name: string, role: string, more: Partial<TeamMember> = {}): TeamMember => ({
  id: name, name, role, color: 1, is_host: false, is_you: false, sessions: [], ...more,
});
const here = [{ chat_session_id: "a", workspace_id: "w1", state: "looking" as const }];
const team = [
  person("Phuoc", "DEV"),
  person("Hiếu", "SA", { color: 2, sessions: here }),
  person("Mai", "BA", { color: 3, sessions: here }),
  person("Hung", "Lead", { is_host: true, is_you: true }),
];

let box: HTMLElement;
let root: Root;

function show(entries: ClaudeChatEntry[] = []) {
  act(() =>
    root.render(
      <ClaudeChatView
        sessionId="a"
        workspaceId="w1"
        isRemote={false}
        chat={{ ...EMPTY_CHAT, status: "ready", started: true, entries }}
        onScreen
        ready
        working={false}
        onReload={() => {}}
        onSend={async () => {}}
        onSendFailed={() => {}}
        onStop={() => {}}
        onOpenTerminal={() => {}}
      />,
    ),
  );
}
const input = () => box.querySelector<HTMLTextAreaElement>("[data-chat-input]")!;
const type = (words: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(input(), words);
    input().setSelectionRange(words.length, words.length);
    input().dispatchEvent(new Event("input", { bubbles: true }));
  });
const press = (key: string) =>
  act(async () => {
    input().dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    // The box gets its text cursor with the next frame.
    await new Promise((done) => requestAnimationFrame(done));
    input().dispatchEvent(new KeyboardEvent("keyup", { key, bubbles: true }));
  });
const options = () => [...box.querySelectorAll<HTMLElement>('[role="option"]')];

beforeEach(() => {
  calls.invoke.mockReset().mockImplementation(async (command) =>
    command === "list_team"
      ? team
      : command === "list_workspace_files"
        ? [{ path: "docs/main.md", is_directory: false }]
        : [],
  );
  useAppStore.setState({
    chatDrafts: {},
    claudePlaces: {},
    claudeTeams: { local: team },
    claudeSessions: { a: makeEntry({ chat_session_id: "a" }) },
  });
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});
afterEach(() => {
  act(() => root.unmount());
  box.remove();
});

it("lists who sees this session first, then the others, and finds names without accents", () => {
  const names = (query: string) => matchPeople(team, "a", query).map(({ name }) => name);
  expect(names("")).toEqual(["Hiếu", "Mai", "Hung", "Phuoc"]);
  expect(names("hieu")).toEqual(["Hiếu"]);
  expect(names("dev")).toEqual(["Phuoc"]);
  expect(names("xyz")).toEqual([]);
  expect(matchPeople([team[3]], "a", "")).toEqual([]);
  // Who is away comes last, but can be tagged.
  const [first, ...others] = matchPeople(team, "a", "");
  const nowAway = team.map((member) => ({ ...member, is_away: member === first }));
  const after = matchPeople(nowAway, "a", "").map(({ name }) => name);
  expect(after).toEqual([...others.map(({ name }) => name), first.name]);
});

it("puts the name that was typed before a role that has the same letters, and oneself last", () => {
  const many = [
    person("Lan", "Hiệu năng", { sessions: here }),
    person("An", "Kỹ sư", { sessions: here, is_you: true }),
    person("Hiếu", "SA"),
    person("An Bình", "DEV", { sessions: here }),
  ];
  const names = (query: string) => matchPeople(many, "a", query).map(({ name }) => name);
  expect(names("hi")).toEqual(["Hiếu", "Lan"]);
  expect(names("an")).toEqual(["An Bình", "An", "Lan"]);
  expect(names("")).toEqual(["Lan", "An Bình", "An", "Hiếu"]);
});

it("keeps the chosen one of many people in sight", async () => {
  const scrolled = vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(() => {});
  show();
  await type("ask @ma");
  await act(async () => {});
  scrolled.mockClear();
  await press("ArrowDown");
  expect(scrolled.mock.contexts).toEqual([options()[1]]);
});

it("offers people before files behind @ and puts the chosen name into the text", async () => {
  show();
  await type("ask @ma");
  await act(async () => {});
  expect(options().map((o) => o.textContent)).toEqual(["MMaiBA", "@docs/main.md"]);
  await press("Enter");
  expect(input().value).toBe("ask @Mai ");
  expect(options()).toEqual([]);
  await type("read @mai");
  await press("ArrowDown");
  await press("Tab");
  expect(input().value).toBe("read @docs/main.md ");
});

it("shows a tag as the person's chip, however Claude has it, and not in code", async () => {
  show([
    prompt("p", "+Mai: which login? See @README.md"),
    text("c", "Waiting for **@Mai** and `@Mai`."),
  ]);
  await act(async () => {});
  const chips = [...box.querySelectorAll<HTMLElement>("span[style*='--person']")].filter((e) =>
    e.textContent?.startsWith("@"),
  );
  expect(chips.map((chip) => chip.textContent)).toEqual(["@Mai", "@Mai"]);
  expect(chips[0].style.getPropertyValue("--person")).toBe("var(--person-4)");
  expect(box.querySelector("[data-prompt] p")!.textContent).toBe("@Mai: which login? See @README.md");
});

it("draws what Claude asks people as a card, and other quotes as quotes", async () => {
  show([
    prompt("p", "go"),
    text("c", "> Lock **parts** too?\n> — @Mai\n\nand\n\n> as @Mai said\n\nand\n\n> really?"),
  ]);
  await act(async () => {});
  const heads = [...box.querySelectorAll("blockquote")].map((quote) => quote.querySelector("div")?.textContent);
  expect(heads).toEqual(["Question for the team", undefined, undefined]);
  expect(box.querySelector("blockquote strong")!.textContent).toBe("parts");
});

it("sends the files that are mentioned, not the people", async () => {
  await sendClaudePrompt("a", "@Mai read @docs/main.md");
  const [, args] = calls.invoke.mock.calls.find(([command]) => command === "send_chat_message")!;
  expect(args).toMatchObject({ content: "@Mai read @docs/main.md", mentionedFiles: ["docs/main.md"] });
});

it("knows a sent message again when its tag has the other mark", () => {
  const sent = { id: "1", text: "@Mai: go on", after: null };
  expect(stillPending([sent], [prompt("p", "+Mai: go on")]).left).toEqual([]);
});
