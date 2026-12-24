import { beforeEach, describe, expect, it, vi } from "vitest";
import { sharedListen } from "./sharedListen";

const host = vi.hoisted(() => ({
  tell: null as ((event: { payload: unknown }) => void) | null,
  unlisten: vi.fn(),
  listen: vi.fn(),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: host.listen }));

describe("sharedListen", () => {
  beforeEach(() => {
    host.unlisten.mockReset();
    host.listen.mockReset().mockImplementation(async (_: string, tell) => {
      host.tell = tell;
      return host.unlisten;
    });
  });

  it("registers once for all, and ends with the last one", async () => {
    const [a, b] = [vi.fn(), vi.fn()];
    const stopA = await sharedListen("changed", a);
    const stopB = await sharedListen("changed", b);
    expect(host.listen).toHaveBeenCalledTimes(1);
    host.tell?.({ payload: 1 });
    stopA();
    host.tell?.({ payload: 2 });
    expect([a, b].map((f) => f.mock.calls.length)).toEqual([1, 2]);
    expect(host.unlisten).not.toHaveBeenCalled();
    stopB();
    stopB();
    await Promise.resolve();
    expect(host.unlisten).toHaveBeenCalledTimes(1);
    await sharedListen("changed", a);
    expect(host.listen).toHaveBeenCalledTimes(2);
  });

  it("says when it can't listen, and tries again for the next", async () => {
    host.listen.mockRejectedValueOnce(new Error("no window"));
    await expect(sharedListen("other", vi.fn())).rejects.toThrow("no window");
    await sharedListen("other", vi.fn());
    expect(host.listen).toHaveBeenCalledTimes(2);
  });
});
