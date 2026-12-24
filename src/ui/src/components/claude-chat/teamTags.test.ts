import { describe, expect, it } from "vitest";
import { findTags, forPeople, withoutTags } from "./teamTags";

// The cases of `team_tags.rs`.
const TEAM = ["Mai", "Mai Anh", "Hiếu", "LVPHUOC"];
const who = (text: string) => findTags(text, TEAM).map((tag) => TEAM[tag.who]);

describe("findTags", () => {
  it.each([
    ["@Mai answers, @hiếu too.", ["Mai", "Hiếu"]],
    ["ask @Mai Anh first", ["Mai Anh"]],
    ["ask @Mai Another", ["Mai"]],
    ["(@lvphuoc) and +Mai: which one?", ["LVPHUOC", "Mai"]],
    ["It is up to @Mai.", ["Mai"]],
    ["@Hiếu\n@Mai", ["Hiếu", "Mai"]],
    ["a ` b @Mai", ["Mai"]],
    ["`x` @Mai ```y``` @Hiếu", ["Mai", "Hiếu"]],
  ])("finds people by their whole name: %s", (text, found) => {
    expect(who(text)).toEqual(found);
  });

  it.each([
    "@Mai.md", "@Mai-notes", "@Mai/src", "@Mai_1", "@Maibe", "a@Mai", "me@mai.vn", "@", "Mai",
    "C++Mai", "3+Mai", "+ Mai", "+Mai.md", "`@Mai`", "```\n@Mai\n```", "```\n@Mai", "@Hie",
  ])("leaves files, addresses and code alone: %s", (text) => {
    expect(who(text)).toEqual([]);
  });

  it("knows a name however its accents were typed", () => {
    const apart = "@Hiếu, then @Mai".normalize("NFD");
    expect(findTags(apart, TEAM).map(({ from, to }) => apart.slice(from, to))).toEqual([
      "@Hiếu".normalize("NFD"),
      "@Mai",
    ]);
    expect(findTags("@Hiếu", ["Hiếu".normalize("NFD")])).toHaveLength(1);
    // "Lê" is not "Le", and "Mai" doesn't begin "Maí".
    expect(findTags("@Lê".normalize("NFD"), ["Le"])).toEqual([]);
    expect(who("@Maí".normalize("NFD"))).toEqual([]);
    expect(who("é@Mai".normalize("NFD"))).toEqual([]);
    expect(who("❤️@Mai")).toEqual(["Mai"]);
  });

  it("tells where they stand", () => {
    expect(findTags("ask @Mai Anh, now", TEAM)).toEqual([{ from: 4, to: 12, who: 1 }]);
    expect(findTags("@Mai", [""])).toEqual([]);
  });
});

it("shows @ to people, and only for people", () => {
  expect(forPeople("+Mai: read @README.md and `+Mai`, then ask +Hiếu", TEAM)).toBe(
    "@Mai: read @README.md and `+Mai`, then ask @Hiếu",
  );
});

it("leaves the files when the people are gone", () => {
  expect(withoutTags("@Mai read @README.md", TEAM)).toBe(" read @README.md");
});
