import { describe, expect, it } from "vitest";
import { dashboardMascotPose } from "./dashboardModel";
import { countSessions, type SessionRow, type SessionState } from "./sessionRows";

function pose(...states: SessionState[]) {
  return dashboardMascotPose(countSessions(states.map((state) => ({ state, open: true }) as SessionRow)));
}

describe("dashboardMascotPose", () => {
  it("is idle with no sessions or only quiet ones", () => {
    expect(pose()).toBe("idle");
    expect(pose("idle", "failed")).toBe("idle");
  });

  it("is working while any agent runs, even with finished work", () => {
    expect(pose("done", "running")).toBe("working");
  });

  it("is done when nothing runs but a session has finished", () => {
    expect(pose("done", "idle")).toBe("done");
  });

  it("leaves whoever waits, a plan included, to the needs-you panel", () => {
    expect(pose("needs-you")).toBe("idle");
  });
});
