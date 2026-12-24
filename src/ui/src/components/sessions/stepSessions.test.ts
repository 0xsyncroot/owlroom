// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const calls = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock("./sessionActions", () => ({ openSession: calls.open }));

import { useAppStore } from "../../stores/useAppStore";
import { stepThroughSessions } from "./stepSessions";

const cycle = vi.fn();
const before = useAppStore.getState();

function rows(...list: { ws: string; id: string; on?: boolean }[]) {
  document.body.innerHTML = list
    .map((r) => `<div data-session-row="${r.id}" data-workspace-id="${r.ws}" aria-selected="${!!r.on}"></div>`)
    .join("");
}

beforeEach(() => {
  calls.open.mockReset();
  cycle.mockReset();
  useAppStore.setState({ selectedWorkspaceId: "w1", diffTabsByWorkspace: {}, fileTabsByWorkspace: {}, cycleWorkspaceTab: cycle });
});
afterEach(() => {
  document.body.innerHTML = "";
  useAppStore.setState({ cycleWorkspaceTab: before.cycleWorkspaceTab, fileTabsByWorkspace: {} });
});

describe("next and previous session", () => {
  it("goes along the rows of the sidebar, across projects, and wraps", () => {
    rows({ ws: "w1", id: "a", on: true }, { ws: "w1", id: "b" }, { ws: "w2", id: "c" });
    stepThroughSessions("next");
    expect(calls.open).toHaveBeenLastCalledWith("w1", "b");
    stepThroughSessions("prev");
    expect(calls.open).toHaveBeenLastCalledWith("w2", "c");
    expect(cycle).not.toHaveBeenCalled();
  });

  it("starts at the near end when nothing in the list is open", () => {
    rows({ ws: "w1", id: "a" }, { ws: "w2", id: "c" });
    stepThroughSessions("next");
    expect(calls.open).toHaveBeenLastCalledWith("w1", "a");
    stepThroughSessions("prev");
    expect(calls.open).toHaveBeenLastCalledWith("w2", "c");
  });

  it("does nothing with one row, and opens a row that has no session yet", () => {
    rows({ ws: "w1", id: "a", on: true });
    stepThroughSessions("next");
    expect(calls.open).not.toHaveBeenCalled();
    rows({ ws: "w1", id: "a", on: true }, { ws: "w2", id: "" });
    stepThroughSessions("next");
    expect(useAppStore.getState().selectedWorkspaceId).toBe("w2");
  });

  it("goes through the open tabs while files are open", () => {
    useAppStore.setState({ fileTabsByWorkspace: { w1: ["a.ts"] } });
    rows({ ws: "w1", id: "a", on: true }, { ws: "w2", id: "c" });
    stepThroughSessions("next");
    expect(cycle).toHaveBeenCalledWith("next");
    expect(calls.open).not.toHaveBeenCalled();
  });
});
