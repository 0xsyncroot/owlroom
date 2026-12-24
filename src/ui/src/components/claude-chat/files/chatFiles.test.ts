import { describe, expect, it } from "vitest";
import { admit, cutName, MAX_BYTES, MAX_FILES, pastedFiles } from "./chatFiles";

const sized = (size_bytes: number, name = "") => ({ size_bytes, name });

describe("admit", () => {
  it("takes what fits and names the rest", () => {
    const big = sized(MAX_BYTES, "big");
    const small = sized(10, "small");
    expect(admit([sized(1)], [big, small])).toEqual({ taken: [small], refused: [big] });
    expect(admit([], [big])).toEqual({ taken: [big], refused: [] });
  });

  it("stops at the number of files", () => {
    const have = Array.from({ length: MAX_FILES - 1 }, () => sized(1));
    const { taken, refused } = admit(have, [sized(1, "a"), sized(1, "b")]);
    expect(taken.map((f) => f.name)).toEqual(["a"]);
    expect(refused.map((f) => f.name)).toEqual(["b"]);
  });
});

describe("pastedFiles", () => {
  const paste = (names: string[], text = "") => ({
    files: names.map((name) => new File(["x"], name)) as unknown as FileList,
    getData: () => text,
  });
  it("takes every file, also several", () => {
    expect(pastedFiles(paste(["image.png"]))).toHaveLength(1);
    expect(pastedFiles(paste(["a.zip", "b.txt"]))).toHaveLength(2);
    expect(pastedFiles(null)).toEqual([]);
  });
  it("takes copied files that come with their names or paths", () => {
    expect(pastedFiles(paste(["b c.txt"], "file:///home/a/b%20c.txt"))).toHaveLength(1);
    expect(pastedFiles(paste(["a.txt", "b.txt"], "C:\\x\\a.txt\r\nC:\\x\\b.txt"))).toHaveLength(2);
  });
  it("leaves text its text", () => {
    expect(pastedFiles(paste(["image.png"], "Total\t120"))).toEqual([]);
  });
});

it("cutName keeps the end of a name", () => {
  expect(cutName("bao-cao-doanh-thu.xlsx")).toEqual(["bao-cao-doanh", "-thu.xlsx"]);
  expect(cutName("a.md")).toEqual(["", "a.md"]);
});
