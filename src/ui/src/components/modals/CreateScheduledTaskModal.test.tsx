// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import type { Repository } from "../../types/repository";
import type { ChatSession } from "../../types/chat";
import type { Workspace } from "../../types/workspace";
import type { ScheduledTask } from "../../services/tauri";

const mocks = vi.hoisted(() => ({
  scheduleWakeup: vi.fn(),
  createCronRoutine: vi.fn(),
  updateScheduledRoutine: vi.fn(),
  listChatSessions: vi.fn(),
  listScheduledRoutines: vi.fn(),
  listScheduledTaskRuns: vi.fn(),
  previewCronRuns: vi.fn(),
  addRepository: vi.fn(),
}));

vi.mock("../../services/tauri", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../services/tauri")>();
  return {
    ...actual,
    scheduleWakeup: mocks.scheduleWakeup,
    createCronRoutine: mocks.createCronRoutine,
    updateScheduledRoutine: mocks.updateScheduledRoutine,
    listChatSessions: mocks.listChatSessions,
    listScheduledRoutines: mocks.listScheduledRoutines,
    listScheduledTaskRuns: mocks.listScheduledTaskRuns,
    previewCronRuns: mocks.previewCronRuns,
    addRepository: mocks.addRepository,
    getDefaultBranch: async () => null,
  };
});

import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import { CreateScheduledTaskModal } from "./CreateScheduledTaskModal";

function makeRepo(id: string, name: string): Repository {
  return {
    id,
    path: `/tmp/${name}`,
    name,
    icon: null,
    path_slug: name,
    created_at: "2026-01-01T00:00:00Z",
    setup_script: null,
    custom_instructions: null,
    sort_order: 0,
    branch_rename_preferences: null,
    setup_script_auto_run: false,
    base_branch: "main",
    default_remote: "origin",
    archive_script: null,
    archive_script_auto_run: false,
    required_inputs: null,
    path_valid: true,
    remote_connection_id: null,
  };
}

function makeWorkspace(id: string, repositoryId: string, name: string): Workspace {
  return {
    id,
    repository_id: repositoryId,
    name,
    branch_name: name,
    worktree_path: `/tmp/wt/${name}`,
    status: "Active",
    agent_status: "Idle",
    status_line: "",
    created_at: "2026-01-01T00:00:00Z",
    sort_order: 0,
    input_values: null,
    remote_connection_id: null,
  };
}

function setControlValue(el: HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement, value: string) {
  const proto = Object.getPrototypeOf(el);
  const descriptor = Object.getOwnPropertyDescriptor(proto, "value");
  descriptor?.set?.call(el, value);
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
}

function makeSession(id: string, workspaceId: string): ChatSession {
  return {
    id,
    workspace_id: workspaceId,
    session_id: null,
    name: id,
    name_edited: true,
    turn_count: 0,
    sort_order: 0,
    status: "Active",
    created_at: "2026-01-01T00:00:00Z",
    archived_at: null,
  } as ChatSession;
}

/** A menu by its label. */
function field(label: string): HTMLSelectElement {
  const named = document.body.querySelector<HTMLSelectElement>(`select[aria-label="${label}"]`);
  if (named) return named;
  const owner = [...document.body.querySelectorAll("label")].find((l) => l.textContent === label);
  return document.getElementById(owner!.htmlFor) as HTMLSelectElement;
}

function choice(name: string): HTMLElement | undefined {
  return [...document.body.querySelectorAll<HTMLElement>('[role="radio"]')].find((r) => r.textContent === name);
}

describe("CreateScheduledTaskModal", () => {
  beforeEach(() => {
    mocks.scheduleWakeup.mockReset().mockResolvedValue({ id: "t1" });
    mocks.createCronRoutine.mockReset().mockResolvedValue({ id: "t2" });
    mocks.updateScheduledRoutine.mockReset().mockResolvedValue({ id: "t1" });
    mocks.listChatSessions.mockReset().mockResolvedValue([]);
    mocks.listScheduledRoutines.mockReset().mockResolvedValue([]);
    mocks.listScheduledTaskRuns.mockReset().mockResolvedValue([]);
    mocks.previewCronRuns.mockReset().mockResolvedValue([]);
    useAppStore.setState({
      activeModal: "createScheduledTask",
      modalData: {},
      repositories: [makeRepo("repo-1", "Owlroom")],
      workspaces: [],
      selectedWorkspaceId: null,
      sessionsByWorkspace: {},
      sessionsLoadedByWorkspace: {},
      selectedSessionIdByWorkspaceId: {},
      disable1mContext: false,
      alternativeBackendsEnabled: false,
      codexEnabled: false,
      antigravityEnabled: false,
      agentBackends: [],
    });
  });

  afterEach(cleanupUi);

  it("allows scheduling a one-shot wakeup with a new workspace and pinned model even when the repo has no workspaces", async () => {
    await renderUi(<CreateScheduledTaskModal />);
    const [repoSelect, wsSelect, modelSelect] = [field("Project"), field("Session"), field("Model")];

    expect(repoSelect.value).toBe("repo-1");
    expect(wsSelect.disabled).toBe(false);
    expect(wsSelect.value).toBe("__new_workspace__");
    // There is no session yet that a run could go on in.
    expect(choice("Goes on in this session")).toBeUndefined();
    expect(modelSelect.value).toBe("__default_model__");
    expect(mocks.listChatSessions).not.toHaveBeenCalled();

    // Pick a specific model for the new workspace run
    await actUi(() => setControlValue(modelSelect, "sonnet"));

    const textarea = document.body.querySelector("textarea")!;
    await actUi(() => setControlValue(textarea, "Triage open issues"));

    const submitBtn = [...document.body.querySelectorAll("button")].at(-1)!;
    expect(submitBtn.disabled).toBe(false);
    await actUi(() => submitBtn.click());

    expect(mocks.scheduleWakeup).toHaveBeenCalledTimes(1);
    expect(mocks.scheduleWakeup).toHaveBeenCalledWith(
      expect.objectContaining({
        repositoryId: "repo-1",
        createNewWorkspace: true,
        backendId: "anthropic",
        model: "sonnet",
        prompt: "Triage open issues",
      }),
    );
  });

  it("allows switching from an existing workspace to new workspace each run for a recurring cron loop", async () => {
    useAppStore.setState({
      repositories: [makeRepo("repo-1", "Owlroom"), makeRepo("repo-2", "Other")],
      workspaces: [
        makeWorkspace("ws-1", "repo-1", "existing-ws"),
        makeWorkspace("ws-2", "repo-2", "other-ws"),
      ],
      selectedWorkspaceId: "ws-1",
      sessionsByWorkspace: { "ws-1": [] },
      sessionsLoadedByWorkspace: { "ws-1": true },
    });

    await renderUi(<CreateScheduledTaskModal />);
    const [repoSelect, wsSelect] = [field("Project"), field("Session")];
    expect(wsSelect.value).toBe("ws-1");
    expect(choice("Starts a new session")).toBeDefined();

    // Every day at nine, until something else is chosen.
    await actUi(() => choice("Repeating")!.click());
    expect(document.body.querySelector<HTMLInputElement>('input[type="time"]')!.value).toBe("09:00");
    await actUi(() => setControlValue(field("How often"), "custom"));

    // Switch workspace to new workspace each run
    await actUi(() => setControlValue(wsSelect, "__new_workspace__"));
    expect(choice("Starts a new session")).toBeUndefined();

    // Switching repo preserves the explicit "new workspace each run" choice
    await actUi(() => setControlValue(repoSelect, "repo-2"));
    expect(wsSelect.value).toBe("__new_workspace__");

    // Fill cron expression and prompt
    const cronInput = document.body.querySelector<HTMLInputElement>('input[placeholder="0 9 * * 1-5"]')!;
    expect(cronInput.value).toBe("0 9 * * *");
    await actUi(() => setControlValue(cronInput, "0 9 * * 1-5"));
    const textarea = document.body.querySelector("textarea")!;
    await actUi(() => setControlValue(textarea, "Check dependencies"));

    const submitBtn = [...document.body.querySelectorAll("button")].at(-1)!;
    await actUi(() => submitBtn.click());

    expect(mocks.createCronRoutine).toHaveBeenCalledTimes(1);
    expect(mocks.createCronRoutine).toHaveBeenCalledWith(
      expect.objectContaining({
        repositoryId: "repo-2",
        createNewWorkspace: true,
        cronExpr: "0 9 * * 1-5",
        prompt: "Check dependencies",
        recurring: true,
      }),
    );
  });

  it("prefills and updates an un-run scheduled task in edit mode", async () => {
    const existing: ScheduledTask = {
      id: "task-edit-1",
      chat_session_id: null,
      workspace_id: null,
      repository_id: "repo-1",
      create_new_session: true,
      create_new_workspace: true,
      kind: "cron",
      name: "daily-triage",
      prompt: "Old prompt",
      reason: null,
      fire_at: null,
      cron_expr: "0 9 * * 1-5",
      recurring: true,
      enabled: true,
      created_at: "2026-12-01T00:00:00Z",
      updated_at: "2026-12-01T00:00:00Z",
      last_fired_at: null,
      next_fire_at: "2026-12-10T09:00:00Z",
      failure_count: 0,
      last_failed_at: null,
      last_error: null,
      disabled_reason: null,
      backend_id: "anthropic",
      model: "opus",
      human_schedule: null,
      last_run: null,
    };
    useAppStore.setState({
      modalData: { editTask: existing },
    });

    await renderUi(<CreateScheduledTaskModal />);
    const [repoSelect, wsSelect, modelSelect] = [field("Project"), field("Session"), field("Model")];
    expect(field("How often").value).toBe("weekdays");
    expect(repoSelect.value).toBe("repo-1");
    expect(wsSelect.value).toBe("__new_workspace__");
    expect(modelSelect.value).toBe("opus");

    const textarea = document.body.querySelector("textarea")!;
    expect(textarea.value).toBe("Old prompt");

    await actUi(() => setControlValue(modelSelect, "haiku"));
    await actUi(() => setControlValue(textarea, "Updated prompt"));

    const submitBtn = [...document.body.querySelectorAll("button")].at(-1)!;
    await actUi(() => submitBtn.click());

    expect(mocks.updateScheduledRoutine).toHaveBeenCalledTimes(1);
    expect(mocks.updateScheduledRoutine).toHaveBeenCalledWith(
      expect.objectContaining({
        id: "task-edit-1",
        kind: "cron",
        repositoryId: "repo-1",
        createNewWorkspace: true,
        backendId: "anthropic",
        model: "haiku",
        cronExpr: "0 9 * * 1-5",
        name: "daily-triage",
        prompt: "Updated prompt",
        recurring: true,
      }),
    );
    expect(mocks.createCronRoutine).not.toHaveBeenCalled();
    expect(mocks.scheduleWakeup).not.toHaveBeenCalled();
  });

  it("goes on in the session that was picked, on the chosen days", async () => {
    useAppStore.setState({
      workspaces: [makeWorkspace("ws-1", "repo-1", "first"), makeWorkspace("ws-2", "repo-1", "second")],
      selectedWorkspaceId: "ws-1",
      sessionsByWorkspace: { "ws-1": [], "ws-2": [makeSession("chat-2", "ws-2")] },
      sessionsLoadedByWorkspace: { "ws-1": true, "ws-2": true },
    });
    mocks.previewCronRuns.mockResolvedValue(["2026-12-28T02:30:00Z"]);
    await renderUi(<CreateScheduledTaskModal />);
    await actUi(() => setControlValue(field("Session"), "ws-2"));
    await actUi(() => choice("Repeating")!.click());
    await actUi(() => setControlValue(field("How often"), "weekly"));
    const day = (name: string) =>
      [...document.body.querySelectorAll<HTMLElement>("[aria-pressed]")].find((b) => b.textContent === name)!;
    for (const name of ["Tue", "Wed", "Thu", "Fri"]) await actUi(() => day(name).click());
    // One day has to stay.
    await actUi(() => day("Mon").click());
    expect(day("Mon").getAttribute("aria-pressed")).toBe("true");
    await actUi(() => day("Sun").click());
    await actUi(() => setControlValue(document.body.querySelector<HTMLInputElement>('input[type="time"]')!, "09:30"));
    await vi.waitFor(() => expect(mocks.previewCronRuns).toHaveBeenLastCalledWith("30 9 * * 0,1"));
    await actUi(() => setControlValue(document.body.querySelector("textarea")!, "Go on"));
    await actUi(() => [...document.body.querySelectorAll("button")].at(-1)!.click());
    expect(mocks.createCronRoutine).toHaveBeenCalledWith(
      expect.objectContaining({ sessionId: "chat-2", cronExpr: "30 9 * * 0,1", recurring: true }),
    );
  });

  it("starts from a template, in a new session, and never over somebody's own prompt", async () => {
    useAppStore.setState({
      modalData: { template: "deps" },
      workspaces: [makeWorkspace("ws-1", "repo-1", "first")],
      selectedWorkspaceId: "ws-1",
      sessionsByWorkspace: { "ws-1": [makeSession("chat-1", "ws-1")] },
      sessionsLoadedByWorkspace: { "ws-1": true },
    });
    await renderUi(<CreateScheduledTaskModal />);
    const textarea = document.body.querySelector("textarea")!;
    expect(textarea.value).toContain("Do not update anything.");
    expect(field("Start from a template").value).toBe("deps");
    await actUi(() => setControlValue(field("Start from a template"), "lead"));
    expect(textarea.value).toContain("TODO.md");
    await actUi(() => [...document.body.querySelectorAll("button")].at(-1)!.click());
    expect(mocks.createCronRoutine).toHaveBeenCalledWith(
      expect.objectContaining({
        workspaceId: "ws-1",
        createNewSession: true,
        cronExpr: "0 22 * * 1-5",
        name: "Work through a list",
      }),
    );
    await actUi(() => setControlValue(textarea, "My own words"));
    expect(document.body.querySelector('[aria-label="Start from a template"]')).toBeNull();
  });

  it("picks a day without the system's calendar, and Escape closes only that", async () => {
    vi.spyOn(navigator, "language", "get").mockReturnValue("c");
    await renderUi(<CreateScheduledTaskModal />);
    const now = new Date();
    const day = document.body.querySelector<HTMLElement>('[aria-haspopup="dialog"]')!;
    await actUi(() => day.click());
    const escape = () => window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await actUi(escape);
    expect(day.getAttribute("aria-expanded")).toBe("false");
    expect(useAppStore.getState().activeModal).toBe("createScheduledTask");

    await actUi(() => day.click());
    await actUi(() => document.body.querySelector<HTMLElement>('button[aria-label="Next"]')!.click());
    const first = [...document.body.querySelectorAll<HTMLElement>("[aria-pressed]")].find((b) => b.textContent === "1")!;
    await actUi(() => first.click());
    await actUi(() => setControlValue(document.body.querySelector<HTMLInputElement>('input[type="time"]')!, "08:05"));
    await actUi(() => setControlValue(document.body.querySelector("textarea")!, "Later"));
    await actUi(() => [...document.body.querySelectorAll("button")].at(-1)!.click());
    const at = new Date(now.getFullYear(), now.getMonth() + 1, 1, 8, 5);
    expect(mocks.scheduleWakeup).toHaveBeenCalledWith(expect.objectContaining({ fireAt: at.toISOString() }));
  });

  it("adds a project without losing what was written", async () => {
    mocks.addRepository.mockResolvedValue(makeRepo("repo-2", "Shop"));
    await renderUi(<CreateScheduledTaskModal />);
    const prompt = document.body.querySelector("textarea")!;
    await actUi(() => setControlValue(prompt, "Check the tests"));
    await actUi(() => setControlValue(field("Project"), "__add_project__"));
    const dialogs = () => document.body.querySelectorAll('[role="dialog"]');
    expect(dialogs()).toHaveLength(2);
    const path = dialogs()[1].querySelector("input")!;
    await actUi(() => setControlValue(path, "/home/me/shop"));
    const buttons = [...dialogs()[1].querySelectorAll("button")];
    await actUi(() => buttons.at(-1)!.click());
    expect(mocks.addRepository).toHaveBeenCalledWith("/home/me/shop");
    expect(dialogs()).toHaveLength(1);
    expect(field("Project").value).toBe("repo-2");
    expect(document.body.querySelector("textarea")!.value).toBe("Check the tests");
  });

  it("can add the first project", async () => {
    useAppStore.setState({ repositories: [] });
    await renderUi(<CreateScheduledTaskModal />);
    expect(field("Project").disabled).toBe(false);
    await actUi(() => setControlValue(field("Project"), "__add_project__"));
    expect(document.body.querySelectorAll('[role="dialog"]')).toHaveLength(2);
  });
});
