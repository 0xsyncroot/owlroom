import { expect, it, vi } from "vitest";
import { recentParses } from "./recentParses";

const make = vi.fn((text: string) => ({ text }));
const reader = (texts: number, characters: number) => {
  const recent = recentParses<{ text: string }>(texts, characters);
  return (text: string) => recent.get(text, () => make(text));
};

it("makes something of a text once", () => {
  const read = reader(10, 100);
  expect(read("a")).toBe(read("a"));
});

it("forgets what was used the longest ago", () => {
  const read = reader(2, 100);
  const [a, b] = [read("a"), read("b")];
  expect(read("a")).toBe(a);
  read("c");
  expect(read("a")).toBe(a);
  expect(read("b")).not.toBe(b);
});

it("keeps no more text than it may, and none that is longer than that", () => {
  const read = reader(10, 10);
  const a = read("aaaaaa");
  read("bbbbbb");
  expect(read("aaaaaa")).not.toBe(a);
  const long = "c".repeat(11);
  expect(read(long)).not.toBe(read(long));
});
