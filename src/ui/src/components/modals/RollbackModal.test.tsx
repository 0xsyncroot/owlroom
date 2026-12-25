// @vitest-environment happy-dom

import { afterEach, describe, expect, it } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import { makeWorkspace } from "../sidebar/sidebarTreeFixtures";
import { cleanupUi, renderUi } from "../ui/test-render";
import { RollbackModal } from "./RollbackModal";

afterEach(cleanupUi);

describe("going back in a conversation", () => {
  it("offers the files too, but never in the project's own folder", async () => {
    const boxes = async (in_project: boolean) => {
      useAppStore.setState({
        activeModal: "rollback",
        modalData: { workspaceId: "w1", sessionId: "s1", checkpointId: "c1", hasFileChanges: true },
        workspaces: [makeWorkspace("w1", { in_project })],
      });
      await renderUi(<RollbackModal />);
      const found = document.querySelectorAll('input[type="checkbox"]').length;
      cleanupUi();
      return found;
    };
    expect(await boxes(false)).toBe(1);
    expect(await boxes(true)).toBe(0);
  });
});
