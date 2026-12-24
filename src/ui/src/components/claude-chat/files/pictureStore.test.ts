import { beforeEach, expect, it, vi } from "vitest";

const load = vi.hoisted(() => vi.fn());
vi.mock("../../../services/tauri/claudeChat", () => ({ loadClaudeChatFile: load }));
import { knowPicture, pictureOf } from "./pictureStore";

beforeEach(() => {
  load.mockReset();
  load.mockResolvedValue({ media_type: "image/png", data_base64: btoa("abc") });
});

it("loads a picture once", async () => {
  const [a, b] = await Promise.all([pictureOf("s", "once", 0), pictureOf("s", "once", 0)]);
  expect(a).toBe(b);
  expect([a.type, a.size]).toEqual(["image/png", 3]);
  expect(load).toHaveBeenCalledOnce();
});

it("tries again after a failure", async () => {
  load.mockRejectedValueOnce(new Error("offline"));
  await expect(pictureOf("s", "again", 0)).rejects.toThrow("offline");
  await expect(pictureOf("s", "again", 0)).resolves.toBeInstanceOf(Blob);
});

it("doesn't load what was sent from here", async () => {
  const blob = new Blob(["x"]);
  knowPicture("s", "own", 1, blob);
  expect(await pictureOf("s", "own", 1)).toBe(blob);
  expect(load).not.toHaveBeenCalled();
});
