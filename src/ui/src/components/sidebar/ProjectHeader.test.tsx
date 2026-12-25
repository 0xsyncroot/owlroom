// @vitest-environment happy-dom

import { afterEach, describe, expect, it } from "vitest";
import "../../i18n";
import type { Repository } from "../../types/repository";
import { cleanupUi, renderUi } from "../ui/test-render";
import { ProjectHeader } from "./ProjectHeader";

function repo(path: string): Repository {
  return { id: "r1", name: "shop", path, path_valid: true, icon: null, remote_connection_id: null } as unknown as Repository;
}

afterEach(cleanupUi);

describe("ProjectHeader", () => {
  const mark = async (path: string) => {
    const { container } = await renderUi(<ProjectHeader repo={repo(path)} collapsed={false} onOpen={() => {}} />);
    return container.querySelector("[role=img]")?.getAttribute("aria-label");
  };

  it("marks a project whose folder is in WSL", async () => {
    expect(await mark("\\\\wsl.localhost\\Ubuntu-24.04\\root\\shop")).toBe("Ubuntu-24.04");
  });

  it("has no mark for a folder of this computer", async () => {
    expect(await mark("C:\\work\\shop")).toBeUndefined();
  });
});
