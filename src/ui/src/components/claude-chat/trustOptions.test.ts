import { describe, expect, it } from "vitest";
import { trustOptions } from "./trustOptions";

const ask = (options: string[], kind: "trust" | "other" = "trust") => ({
  id: "q", kind, title: "", lines: [], path: "/x", options,
});

describe("trustOptions", () => {
  it("finds yes and no wherever they stand", () => {
    const found = { yes: "Yes, I trust this repository", no: "No, exit" };
    expect(trustOptions(ask([found.no, found.yes]))).toEqual(found);
    expect(trustOptions(ask([found.yes, found.no]))).toEqual(found);
  });

  it("leaves other questions for the host in Claude Code's own words", () => {
    const bypass = ask(["No, exit", "Yes, I accept"]);
    expect(trustOptions(bypass)).toBeNull();
    expect(trustOptions({ ...bypass, path: null })).toBeNull();
    expect(trustOptions({ ...ask(["No", "Yes, I trust it"]), path: null })).toBeNull();
  });

  it("doesn't guess", () => {
    expect(trustOptions(ask(["No, exit", "Yes", "Yes, and don't ask again"]))).toBeNull();
    expect(trustOptions(ask(["Exit", "Trust"]))).toBeNull();
    expect(trustOptions(ask(["Nothing", "Yes"]))).toBeNull();
    expect(trustOptions(ask(["No", "Yes"], "other"))).toBeNull();
  });
});
