import { expect, it, vi } from "vitest";

const load = vi.hoisted(() => vi.fn());
vi.mock("../../../services/tauri/claudeChat", () => ({ loadClaudeChatFile: load }));
import { knowPicture, pictureOf } from "./pictureStore";

it("keeps the last pictures up to a size, not a number", async () => {
  load.mockResolvedValue({ media_type: "image/png", data_base64: btoa("abc") });
  const large = new Blob([new Uint8Array(20 * 1024 * 1024)]);
  for (const index of [0, 1, 2]) {
    knowPicture("s", "large", index, large);
    await Promise.resolve();
  }
  expect(await pictureOf("s", "large", 2)).toBe(large);
  expect(await pictureOf("s", "large", 1)).toBe(large);
  expect(load).not.toHaveBeenCalled();
  expect((await pictureOf("s", "large", 0)).size).toBe(3);
  expect(load).toHaveBeenCalledOnce();
});
