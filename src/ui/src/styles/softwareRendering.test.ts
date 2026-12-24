import { globSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const SRC = join(__dirname, "..");
const files = globSync("**/*.css", { cwd: SRC });

/** Still to be cleaned by their owners. Only ever remove a line here. */
const LEFT: string[] = [];

describe("CSS on a machine without a GPU", () => {
  it("finds the style sheets", () => {
    expect(files.length).toBeGreaterThan(100);
  });

  // Both are drawn again on the CPU, pixel by pixel, for every frame that
  // changes something behind or inside them.
  it.each(["backdrop-filter:", "filter: blur("])("has no `%s`", (rule) => {
    const found = files.filter((file) => {
      const css = readFileSync(join(SRC, file), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
      return css.replace(/:\s*/g, ": ").includes(rule.replace(/:$/, ": ").trim());
    });
    expect(found.map((file) => file.replaceAll("\\", "/")).filter((f) => !LEFT.includes(f))).toEqual([]);
  });
});
