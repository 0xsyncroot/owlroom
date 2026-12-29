// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../../i18n";
import { useAppStore } from "../../../stores/useAppStore";
import type { ClaudeOverview, ClaudeTask } from "../../../types/claudeOverview";
import type { ClaudeToolEntry } from "../../../types/claudeChat";
import type { Repository, Workspace } from "../../../types";
import { makeEntry } from "../../claude-session/testing";
import { actUi, cleanupUi, renderUi } from "../../ui/test-render";
import { BackgroundTasks } from "./BackgroundTasks";
import { EnvironmentSection } from "./EnvironmentSection";
import { FilesSection } from "./FilesSection";
import {
  checklistOf,
  cutPath,
  fewAround,
  folderAbove,
  insideProject,
  shortPath,
  taskCalls,
  wslSystem,
} from "./overviewModel";

const host = vi.hoisted(() => ({
  send: vi.fn(async () => {}),
  shell: vi.fn(),
  platform: vi.fn(() => "linux"),
}));
vi.mock("../../claude-session/sendClaudePrompt", () => ({ sendClaudePrompt: host.send }));
vi.mock("../../../services/tauri/sessionOffers", () => ({ getSessionShell: host.shell }));
vi.mock("../../../hotkeys/platform", async (original) => ({
  ...(await original<typeof import("../../../hotkeys/platform")>()),
  getHotkeyPlatform: host.platform,
}));

const task = (id: string, over: Partial<ClaudeTask> = {}): ClaudeTask => ({
  id,
  kind: "agent",
  title: `Task ${id}`,
  started_ms: 1000,
  ended_ms: null,
  status: "running",
  entry_id: `e-${id}`,
  ...over,
});
const overview = (over: Partial<ClaudeOverview>): ClaudeOverview => ({
  tasks: [],
  finished: 0,
  failed: 0,
  files: [],
  ...over,
});
const workspace = {
  id: "w1",
  repository_id: "r1",
  branch_name: "main",
  worktree_path: "/home/me/shop",
  remote_connection_id: null,
} as Workspace;
const buttons = (container: HTMLElement) => [...container.querySelectorAll("button")];
const byText = (container: HTMLElement, text: string) =>
  buttons(container).find((b) => (b.getAttribute("aria-label") ?? b.textContent)?.includes(text));

beforeEach(() => {
  host.send.mockClear();
  useAppStore.setState({
    workspaces: [workspace],
    sessionsByWorkspace: {},
    claudeSessions: { s1: makeEntry() },
    claudeSessionEnds: {},
    claudePlaceAsked: null,
    localServerRunning: true,
    diffFiles: [],
  });
});
afterEach(cleanupUi);

describe("background tasks", () => {
  it("shows four of thirty that run, the others on demand, the finished ones folded", async () => {
    const tasks = Array.from({ length: 30 }, (_, i) => task(String(i), { started_ms: i }));
    tasks.push(task("old", { status: "failed", ended_ms: 5000 }));
    const { container } = await renderUi(
      <BackgroundTasks
        workspaceId="w1"
        sessionId="s1"
        overview={overview({ tasks, finished: 12, failed: 2 })}
      />,
    );
    const titles = () =>
      buttons(container)
        .map((b) => b.title)
        .filter((title) => title.startsWith("Task"));
    expect(titles()).toEqual(["Task 29", "Task 28", "Task 27", "Task 26"]);
    await actUi(() => byText(container, "Show 26 more")?.click());
    expect(titles()).toHaveLength(30);
    expect(byText(container, "12 finished")?.textContent).toContain("2 failed");
    await actUi(() => byText(container, "12 finished")?.click());
    expect(titles().at(-1)).toBe("Task old");
    expect(container.textContent).toContain("Only the last one is listed.");
  });

  it("goes to the place in the conversation, and to Claude Code to manage it", async () => {
    const { container } = await renderUi(
      <BackgroundTasks workspaceId="w1" sessionId="s1" overview={overview({ tasks: [task("1")] })} />,
    );
    await actUi(() => byText(container, "Task 1")?.click());
    expect(useAppStore.getState().claudePlaceAsked).toEqual({ sessionId: "s1", entryId: "e-1" });
    await actUi(() => byText(container, "Manage in Claude Code")?.click());
    expect(host.send).toHaveBeenCalledWith("s1", "/tasks");
  });

  it("sends nothing of Claude Code's to another agent", async () => {
    useAppStore.setState({ claudeSessions: { s1: makeEntry({ agent: "codex" }) } });
    const { container } = await renderUi(
      <BackgroundTasks workspaceId="w1" sessionId="s1" overview={overview({ tasks: [task("1")] })} />,
    );
    expect(byText(container, "Task 1")).toBeDefined();
    expect(byText(container, "Manage in Claude Code")).toBeUndefined();
  });

  it("is not there without any", async () => {
    const { container } = await renderUi(
      <BackgroundTasks workspaceId="w1" sessionId="s1" overview={overview({})} />,
    );
    expect(container.innerHTML).toBe("");
  });
});

describe("the path of a file", () => {
  it("starts at the project, else at the person's own folder", () => {
    expect(shortPath("/home/me/shop/.claude/CLAUDE.md", "/home/me/shop")).toBe(".claude/CLAUDE.md");
    expect(shortPath("D:\\shop\\CLAUDE.md", "D:\\shop")).toBe("CLAUDE.md");
    expect(shortPath("/home/me/shopping/CLAUDE.md", "/home/me/shop")).toBe("~/shopping/CLAUDE.md");
    expect(shortPath("C:\\Users\\me\\.claude\\CLAUDE.md", "")).toBe("~\\.claude\\CLAUDE.md");
  });
});

describe("environment", () => {
  it("shows the MCP servers in the app, also while Claude works", async () => {
    useAppStore.setState({ claudeSessions: { s1: makeEntry({ state: "running" }) } });
    const { container } = await renderUi(
      <EnvironmentSection workspace={workspace} sessionId="s1" />,
    );
    await actUi(() => byText(container, "Connectors")?.click());
    expect(useAppStore.getState().activeModal).toBe("sessionServers");
    expect(host.send).not.toHaveBeenCalled();
    useAppStore.getState().closeModal();
  });

  it("says on Windows what Claude's commands run in", async () => {
    const text = async () =>
      (await renderUi(<EnvironmentSection workspace={workspace} sessionId="s1" />)).container.textContent;
    useAppStore.setState({ claudeSessions: { s1: makeEntry() } });
    host.shell.mockResolvedValue({ is_git_bash: true, program: "C:/Git/bin/bash.exe", git_is_missing: false });
    expect(await text()).not.toContain("Commands run in");
    expect(host.shell).not.toHaveBeenCalled();
    host.platform.mockReturnValue("windows");
    expect(await text()).toContain("Commands run in Git Bash");
    host.shell.mockResolvedValue({ is_git_bash: false, program: null, git_is_missing: true });
    expect(await text()).toContain("Commands run in PowerShell");
    host.platform.mockReturnValue("linux");
  });

  it("says why a command can't run while Claude works on another machine", async () => {
    const far = { connectionId: "far" };
    useAppStore.setState({ claudeSessions: { s1: makeEntry({ ...far, state: "running" }) } });
    const { container } = await renderUi(
      <EnvironmentSection workspace={workspace} sessionId="s1" />,
    );
    const row = byText(container, "Connectors");
    expect(row?.title).toBe("Possible once Claude is done.");
    await actUi(() => row?.click());
    expect(host.send).not.toHaveBeenCalled();
    await actUi(() => useAppStore.setState({ claudeSessions: { s1: makeEntry(far) } }));
    await actUi(() => byText(container, "Connectors")?.click());
    expect(host.send).toHaveBeenCalledWith("s1", "/mcp");
  });

  it("opens the instructions and the memory in the app, also while Claude works", async () => {
    const entry = makeEntry({ state: "running" });
    useAppStore.setState({ claudeSessions: { s1: entry }, activeModal: null });
    const { container } = await renderUi(
      <EnvironmentSection workspace={workspace} sessionId="s1" />,
    );
    await actUi(() => byText(container, "Instructions")?.click());
    expect(useAppStore.getState().activeModal).toBe("claudeInstructions");
    expect(useAppStore.getState().modalData).toMatchObject({ sessionId: "s1", folder: "/home/me/shop" });
    await actUi(() => byText(container, "Memory")?.click());
    expect(useAppStore.getState().activeModal).toBe("claudeMemory");
    expect(host.send).not.toHaveBeenCalled();
    // Claude's notes stay with the person at its computer.
    await actUi(() =>
      useAppStore.setState({ claudeSessions: { s1: { ...entry, connectionId: "c1" } } }),
    );
    expect(byText(container, "Instructions")).toBeDefined();
    expect(byText(container, "Memory")).toBeUndefined();
  });

  it("has only folder and branch for another agent's session", async () => {
    useAppStore.setState({ claudeSessions: {} });
    const { container } = await renderUi(
      <EnvironmentSection workspace={workspace} sessionId="x" />,
    );
    expect(container.querySelectorAll("li")).toHaveLength(2);
    expect(container.querySelector('[role="switch"]')).toBeNull();
  });

  it("names the computer beside the title, not in a row", async () => {
    const show = async (over: Partial<Workspace>) => {
      const { container } = await renderUi(
        <EnvironmentSection workspace={{ ...workspace, ...over }} sessionId="x" />,
      );
      const section = container.querySelector("section")!;
      expect(section.querySelector("h3")?.textContent).toBe("Environment");
      const rows = [...section.querySelectorAll("li")].map((row) => row.textContent);
      const place = section.querySelector("h3")!.nextElementSibling as HTMLElement;
      expect(rows).not.toContain(place.textContent);
      // A long name is cut, so all of it is in the tooltip.
      expect(place.title).toBe(place.textContent);
      return place.textContent;
    };
    expect(await show({})).toBe("This computer");
    expect(await show({ worktree_path: "\\\\wsl.localhost\\Ubuntu\\home\\me\\shop" })).toContain("Ubuntu");
    expect(await show({ remote_connection_id: "c1" })).not.toBe("This computer");
  });

  it("shows the project with the folder above it, and no branch where there is none", async () => {
    useAppStore.setState({ repositories: [{ id: "r1", name: "shop" } as Repository] });
    const plain = { ...workspace, branch_name: "", in_project: true };
    const { container } = await renderUi(<EnvironmentSection workspace={plain} sessionId="x" />);
    const rows = [...container.querySelectorAll("li")].map((row) => row.textContent);
    expect(rows).toEqual(["shop·~"]);
  });
});

describe("files", () => {
  it("opens the ones in the project", async () => {
    const files = [
      { path: "/home/me/shop/src/a.ts", at_ms: 2 },
      { path: "/etc/hosts", at_ms: 1 },
    ];
    const openFileTab = vi.fn();
    useAppStore.setState({ openFileTab });
    const { container } = await renderUi(<FilesSection workspace={workspace} files={files} />);
    expect(buttons(container)).toHaveLength(1);
    await actUi(() => buttons(container)[0].click());
    expect(openFileTab).toHaveBeenCalledWith("w1", "src/a.ts");
  });
});

describe("the model", () => {
  it("names a file from the project's folder, on Windows too", () => {
    expect(insideProject("C:\\Work\\shop\\src\\a.ts", "c:\\work\\shop")).toBe("src/a.ts");
    expect(insideProject("/work/shop-2/a.ts", "/work/shop")).toBeNull();
    expect(insideProject("./src/a.ts", null)).toBe("src/a.ts");
    expect(cutPath("/home/me/shop")).toEqual({ folder: "/home/me", name: "", end: "/shop" });
    expect(cutPath("src/postcodes-with-country-prefix.test.ts")).toEqual({
      folder: "src",
      name: "/postcodes-with-country-",
      end: "prefix.test.ts",
    });
  });

  it("says where a project's folder is without its name", () => {
    expect(folderAbove("/home/me/develop/shop", "shop")).toBe("~/develop");
    expect(folderAbove("/root/work/shop", "work/shop")).toBe("~/work");
    expect(folderAbove("C:\\Users\\Me\\work\\shop", "shop")).toBe("~\\work");
    expect(folderAbove("/srv/shop", "shop")).toBe("/srv");
    // A copy of its own has another name, and a renamed project too.
    expect(folderAbove("/home/me/.owlroom/workspaces/shop/calm-ivy", "shop")).toBe(
      "~/.owlroom/workspaces/shop/calm-ivy",
    );
    expect(folderAbove("/homes/me/shop", undefined)).toBe("/homes/me/shop");
  });

  it("knows a folder in WSL", () => {
    expect(wslSystem("\\\\wsl.localhost\\Ubuntu-24.04\\root\\shop")).toBe("Ubuntu-24.04");
    expect(wslSystem("\\\\wsl$\\Debian\\home")).toBe("Debian");
    expect(wslSystem("\\\\server\\share\\shop")).toBeNull();
    expect(wslSystem(null)).toBeNull();
  });

  it("shows the list from where Claude is", () => {
    const list = [0, 1, 2, 3, 4, 5, 6];
    expect(fewAround(list, 0)).toEqual([0, 1, 2, 3]);
    expect(fewAround(list, 3)).toEqual([2, 3, 4, 5]);
    expect(fewAround(list, 6)).toEqual([3, 4, 5, 6]);
  });

  it("reads Claude's checklist from the conversation", () => {
    const call = (id: string, todos: object[]) =>
      ({
        kind: "tool",
        id,
        name: "TodoWrite",
        input: JSON.stringify({ todos }),
        status: "done",
        title: "",
        result: "",
      }) as unknown as ClaudeToolEntry;
    const entries = [
      call("1", [{ content: "One", status: "pending" }]),
      { ...call("x", []), name: "Read" },
      call("2", [{ content: "One", status: "completed" }]),
    ];
    const calls = taskCalls(entries);
    expect(calls.map((c) => c.id)).toEqual(["1", "2"]);
    expect(checklistOf(calls).map((t) => [t.description, t.status])).toEqual([["One", "completed"]]);
  });
});
