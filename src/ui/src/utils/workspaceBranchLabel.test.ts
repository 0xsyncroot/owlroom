import { describe, expect, it } from "vitest";
import { workspaceBranchLabel, workspaceNameTitle } from "./workspaceBranchLabel";

describe("workspaceBranchLabel", () => {
  it("is empty when the branch is the name, with or without a prefix", () => {
    expect(workspaceBranchLabel("refund-webhook", "dev/refund-webhook")).toBeNull();
    expect(workspaceBranchLabel("refund-webhook", "acme/dev/refund-webhook")).toBeNull();
    expect(workspaceBranchLabel("main", "main")).toBeNull();
    expect(workspaceBranchLabel("main", "")).toBeNull();
    expect(workspaceBranchLabel("main", null)).toBeNull();
  });

  it("is the whole branch when it says something the name does not", () => {
    expect(workspaceBranchLabel("tax rules", "dev/tax-rules-eu")).toBe("dev/tax-rules-eu");
    expect(workspaceBranchLabel("webhook", "dev/refund-webhook")).toBe("dev/refund-webhook");
  });
});

describe("workspaceNameTitle", () => {
  it("keeps the full branch reachable when its line is hidden", () => {
    expect(workspaceNameTitle("refund-webhook", "dev/refund-webhook")).toBe(
      "refund-webhook\ndev/refund-webhook",
    );
    expect(workspaceNameTitle("main", "main")).toBe("main");
  });
});
