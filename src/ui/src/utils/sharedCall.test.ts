import { describe, expect, it, vi } from "vitest";
import { sharedCall } from "./sharedCall";

describe("sharedCall", () => {
  it("asks once for what is asked twice at the same moment, and again later", async () => {
    const ask = vi.fn(async () => "answer");
    const [a, b] = [sharedCall("get", { id: 1 }, ask), sharedCall("get", { id: 1 }, ask)];
    expect(await Promise.all([a, b])).toEqual(["answer", "answer"]);
    expect(ask).toHaveBeenCalledTimes(1);
    await sharedCall("get", { id: 1 }, ask);
    await sharedCall("get", { id: 2 }, ask);
    expect(ask).toHaveBeenCalledTimes(3);
  });

  it("asks again after a failure", async () => {
    const ask = vi.fn().mockRejectedValueOnce("gone").mockResolvedValue("answer");
    await expect(sharedCall("get", {}, ask)).rejects.toBe("gone");
    expect(await sharedCall("get", {}, ask)).toBe("answer");
  });
});
