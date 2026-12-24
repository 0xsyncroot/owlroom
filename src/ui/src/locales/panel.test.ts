import { describe, expect, it } from "vitest";

const files = import.meta.glob<Record<string, string>>("./*/panel.json", {
  eager: true,
  import: "default",
});
const english = files["./en/panel.json"];
const placeholders = (s: string) => (s.match(/{{\w+}}/g) ?? []).sort();

describe("panel.json", () => {
  it("is there for all seven languages", () => {
    expect(Object.keys(files)).toHaveLength(7);
  });

  it.each(Object.keys(files))("%s has every text with the same values in it", (path) => {
    const texts = files[path];
    expect(Object.keys(texts).sort()).toEqual(Object.keys(english).sort());
    for (const [key, text] of Object.entries(english)) {
      // A language may write out the one: "only the last".
      if (!key.endsWith("_one")) {
        expect(placeholders(texts[key]), key).toEqual(placeholders(text));
      }
      expect(texts[key].trim(), key).not.toBe("");
    }
  });
});
