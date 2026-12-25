// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatSession, Repository, Workspace } from "../../types";
import type { TeamMember } from "../../types/claudeTeam";
import { makeEntry } from "../claude-session/testing";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { HumanTeam } from "./HumanTeam";
import { keepUnchanged } from "./team";
import { hasPersonRing, personColor, personInitials } from "./personColor";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string) => Promise<unknown>>(),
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

const person = (over: Partial<TeamMember>): TeamMember => ({
  id: over.name ?? "x",
  name: "Mai",
  role: "BA",
  color: 1,
  is_host: false,
  is_you: false,
  sessions: [],
  ...over,
});
const at = (chat_session_id: string, workspace_id: string, state: "typing" | "looking") => ({
  chat_session_id,
  workspace_id,
  state,
});

beforeEach(() => {
  host.invoke.mockReset();
  vi.spyOn(console, "error").mockImplementation(() => {});
  const ws = (id: string, repository_id: string) =>
    ({ id, name: id, repository_id, status: "Active" }) as Workspace;
  const chat = (id: string, workspace_id: string, name: string) =>
    ({ id, workspace_id, name, name_edited: true, sort_order: 0 }) as ChatSession;
  useAppStore.setState({
    repositories: [
      { id: "r1", name: "shop" },
      { id: "r2", name: "mail" },
    ] as Repository[],
    workspaces: [ws("w1", "r1"), ws("w2", "r2")],
    sessionsByWorkspace: {
      w1: [chat("s1", "w1", "Fix login"), chat("s2", "w1", "Prices")],
      w2: [chat("s3", "w2", "Queue")],
    },
    claudeSessions: {},
    claudeTeams: {},
    selectedWorkspaceId: null,
    selectedSessionIdByWorkspaceId: {},
  });
});
afterEach(async () => {
  await cleanupUi();
  vi.restoreAllMocks();
  // The team is followed a moment longer, for the next part of the screen.
  await new Promise((done) => setTimeout(done, 5));
});

const items = (container: HTMLElement) =>
  [...container.querySelectorAll("li")].map((li) => li.textContent);

/** Without the signs, which screen readers get as pictures. */
const names = (container: HTMLElement) =>
  [...container.querySelectorAll("li")].map((li) => {
    const row = li.cloneNode(true) as HTMLElement;
    row.querySelectorAll("svg, [aria-hidden]").forEach((sign) => sign.remove());
    return row.textContent;
  });

describe("HumanTeam", () => {
  it("lists a person once, however many sessions they look at", async () => {
    host.invoke.mockResolvedValue([
      person({
        name: "Mai",
        sessions: [at("s1", "w1", "looking"), at("s3", "w2", "typing"), at("s2", "w1", "looking")],
      }),
      person({ name: "Lan" }),
      person({ name: "Minh", role: "Dev", is_host: true, is_you: true }),
    ]);
    const { container } = await renderUi(<HumanTeam connectionId={null} />);
    expect(names(container)).toEqual(["Lan - BA", "Mai - BA", "Minh - DevYou"]);
    // This is the machine that is shared, so the names can be changed.
    const buttons = [...container.querySelectorAll("button")];
    expect(buttons.map((button) => button.title)).toEqual(Array(3).fill("Change name and emoji"));
  });

  it("shows who is there, who stepped away and who closed the app", async () => {
    host.invoke.mockResolvedValue([
      person({ name: "Minh", role: "Dev", is_host: true, is_you: true }),
      person({ name: "Tú", role: "", is_idle: true }),
      person({ name: "An", is_away: true }),
    ]);
    const { container } = await renderUi(<HumanTeam connectionId={null} />);
    expect(names(container)).toEqual(["Tú", "Minh - DevYou", "An - BA"]);
    const signs = [...container.querySelectorAll("[data-presence]")];
    expect(signs.map((sign) => sign.getAttribute("data-presence"))).toEqual(["idle", "here", "off"]);
    expect(signs[1].getAttribute("aria-label")).toBe("At the computer");
    expect(container.querySelector("h3")?.textContent).toBe("Human Team3");
    expect(container.querySelectorAll("[data-away]")).toHaveLength(1);
    expect(container.innerHTML).toContain("told when they are back");
  });

  it("follows the event of its machine only", async () => {
    host.invoke.mockResolvedValue([]);
    const { container } = await renderUi(<HumanTeam connectionId={null} />);
    expect(container.textContent).toContain("Nobody else is here yet.");
    const tell = (connection_id: string | null) =>
      actUi(() =>
        host.listeners.get("claude-team")?.({
          payload: { connection_id, members: [person({ name: "Lan" })] },
        }),
      );
    await tell("c1");
    expect(container.textContent).not.toContain("Lan");
    await tell(null);
    await vi.waitFor(() => expect(container.textContent).toContain("Lan"));
  });

  it("starts with who is in the open session", async () => {
    useAppStore.setState({ selectedWorkspaceId: "w2", selectedSessionIdByWorkspaceId: { w2: "s3" } });
    host.invoke.mockResolvedValue([
      person({ name: "An", role: "", sessions: [at("s1", "w1", "looking")] }),
      person({ name: "Tú", role: "", sessions: [at("s3", "w2", "looking")] }),
    ]);
    const { container } = await renderUi(<HumanTeam connectionId={null} />);
    expect(names(container)).toEqual(["Tú", "An"]);
    expect(container.querySelector("h3")?.textContent).toBe("Human Team2");
    expect(container.querySelector("input")).toBeNull();
  });

  it("knows the people of an older host from its sessions", async () => {
    host.invoke.mockRejectedValue("Unknown method: list_team");
    const viewers = [
      { id: "local", name: "Minh", role: "Dev" },
      { id: "v2", name: "Mai", role: "BA" },
    ];
    useAppStore.setState({
      claudeSessions: {
        s1: makeEntry({ chat_session_id: "s1", viewers, typing: ["v2"] }),
        s2: makeEntry({ chat_session_id: "s2", viewers: viewers.slice(1) }),
      },
    });
    const { container } = await renderUi(<HumanTeam connectionId={null} />);
    expect(names(container)).toEqual(["Mai - BA", "Minh - DevYou"]);
  });
});

describe("fifty people", () => {
  const fifty = (idle = -1) =>
    Array.from({ length: 50 }, (_, i) =>
      person({
        id: `v${i}`,
        name: `Person ${String(i).padStart(2, "0")}`,
        role: i % 10 === 0 ? "Kế toán" : "",
        is_idle: i === idle,
        sessions: [i < 20 ? at("s3", "w2", "looking") : at("s1", "w1", "looking")],
      }),
    );
  const tell = (members: TeamMember[]) =>
    host.listeners.get("claude-team")?.({ payload: { connection_id: null, members } });
  beforeEach(() => {
    useAppStore.setState({ selectedWorkspaceId: "w2", selectedSessionIdByWorkspaceId: { w2: "s3" } });
    host.invoke.mockResolvedValue(fifty());
  });

  it("are counted, shown a few at a time, and found by name or role without accents", async () => {
    const { container } = await renderUi(<HumanTeam connectionId={null} />);
    expect(container.querySelector("h3")?.textContent).toBe("Human Team50");
    expect(items(container)[0]).toBe("In this session20");
    expect(names(container)[1]).toBe("Person 00 - Kế toán");
    expect(items(container)).toHaveLength(1 + 8 + 1);
    const more = [...container.querySelectorAll("button")].at(-1)!;
    expect(more.textContent).toContain("42");
    await actUi(() => more.click());
    expect(items(container)).toContain("Elsewhere30");

    const search = container.querySelector("input")!;
    const type = (text: string) =>
      actUi(() => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(search, text);
        search.dispatchEvent(new Event("input", { bubbles: true }));
      });
    await type("ke toan");
    expect(items(container).filter((text) => text?.includes("Kế toán"))).toHaveLength(5);
    await type("nobody");
    expect(items(container)).toEqual(["No matches."]);
    await actUi(() =>
      search.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })),
    );
    expect(search.value).toBe("");
  });

  it("change the list at most four times a second", async () => {
    const { container } = await renderUi(<HumanTeam connectionId={null} />);
    const changes: number[] = [];
    const observer = new MutationObserver(() => changes.push(performance.now()));
    observer.observe(container, { childList: true, subtree: true, characterData: true });
    const start = performance.now();
    for (let i = 0; performance.now() - start < 1000; i++) {
      await actUi(async () => {
        tell(fifty(i % 8));
        await new Promise((done) => setTimeout(done, 5));
      });
    }
    observer.disconnect();
    expect(changes.length).toBeGreaterThan(1);
    expect(changes.length).toBeLessThanOrEqual(5);
  });

  it("stay the same objects while they do the same", () => {
    const before = fifty();
    const after = keepUnchanged(before, fifty(3));
    expect(after.filter((member, i) => member !== before[i]).map((m) => m.id)).toEqual(["v3"]);
  });
});

it("gives twelve colours, then the same ones with a ring", () => {
  expect(personColor(0)).toBe("var(--person-1)");
  expect(personColor(11)).toBe("var(--person-12)");
  expect(personColor(12)).toBe("var(--person-1)");
  expect([hasPersonRing(11), hasPersonRing(12), hasPersonRing(null)]).toEqual([false, true, false]);
  expect(personColor(null)).toBe("var(--text-muted)");
  expect([personInitials("Mai Anh"), personInitials("đức"), personInitials(" ")]).toEqual([
    "MA",
    "Đ",
    "?",
  ]);
});
