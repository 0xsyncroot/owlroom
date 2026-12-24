import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { isGeneratedName, PLANTS } from "./generatedNames";

describe("made-up folder names", () => {
  it("knows the same plants as the generator in Rust", () => {
    const rust = readFileSync(resolve(__dirname, "../../../../names/plants.rs"), "utf8");
    const list = [...rust.matchAll(/^\s+"([a-z-]+)",/gm)].map((m) => m[1]);
    expect(list.length).toBeGreaterThan(50);
    expect(PLANTS).toEqual(list);
  });

  it.each(["wobbly-columbine", "brave-morning-glory", "wobbly-columbine-2", "wobbly-columbine-fork-3"])(
    "takes %s for one",
    (name) => expect(isGeneratedName(name)).toBe(true),
  );

  it.each(["fix-cart", "checkout-redesign", "rose", "issue-12-wobbly-columbine", "worker-1"])(
    "takes %s for a name a person gave",
    (name) => expect(isGeneratedName(name)).toBe(false),
  );
});
