// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { RemoteConnectionInfo } from "../../types/remote";
import type { Repository } from "../../types/repository";
import type { Workspace } from "../../types/workspace";
import { cleanupUi, renderUi } from "../ui/test-render";
import { ComposerFooter } from "./ComposerFooter";

const show = async (over: Partial<Workspace>) => {
  const workspace = {
    id: "w1",
    repository_id: "r1",
    branch_name: "main",
    worktree_path: "/home/me/develop/shop",
    remote_connection_id: null,
    in_project: true,
    ...over,
  } as Workspace;
  useAppStore.setState({
    workspaces: [workspace],
    repositories: [{ id: "r1", name: "shop" } as Repository],
    remoteConnections: [{ id: "far", name: "OFFICE-PC" } as RemoteConnectionInfo],
  });
  const { container } = await renderUi(
    <ComposerFooter sessionId="s1" workspaceId="w1" model={null} effort={null} />,
  );
  return container.textContent;
};

beforeEach(() => useAppStore.setState({ claudeSessions: {}, claudeChats: {} }));
afterEach(cleanupUi);

describe("the line under the message box", () => {
  it("says in which project Claude works, and on which branch", async () => {
    expect(await show({})).toBe("shopmain");
  });

  it("has no branch where there is none", async () => {
    expect(await show({ branch_name: "" })).toBe("shop");
  });

  it("names the machine when it isn't simply this one", async () => {
    expect(await show({ worktree_path: "\\\\wsl.localhost\\Ubuntu-24.04\\root\\shop" })).toBe(
      "shopUbuntu-24.04main",
    );
    expect(await show({ remote_connection_id: "far" })).toBe("shopOFFICE-PCmain");
  });
});
