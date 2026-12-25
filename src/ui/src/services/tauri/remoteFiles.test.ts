import { beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import { listFileNames, listWorkspaceFiles } from "./fileMentions";
import { readWorkspaceFileBytes, readWorkspaceFileForViewer } from "./files";
import { setRemoteRoutingResolver } from "./remoteRouting";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: class {} }));

const asked = () => invoke.mock.calls.map(([command, args]) => [command, args.method, args.params]);

beforeEach(() => {
  invoke.mockReset();
  setRemoteRoutingResolver({
    connectionForWorkspace: (id) => (id.startsWith("far") ? "conn" : null),
    connectionForSession: () => null,
  });
});

describe("files of a paired machine", () => {
  it("lists them there, and gives the same list while nothing changed", async () => {
    invoke.mockResolvedValueOnce({ mark: "m1", files: ["docs/", "docs/plan.md"] });
    const first = await listWorkspaceFiles("far-1");
    expect(first).toEqual([
      { path: "docs/", is_directory: true },
      { path: "docs/plan.md", is_directory: false },
    ]);
    invoke.mockResolvedValueOnce({ mark: "m1" });
    expect(await listFileNames("far-1")).toBe(first);
    expect(asked()).toEqual([
      ["send_remote_command", "list_workspace_files", { workspace_id: "far-1" }],
      ["send_remote_command", "list_workspace_files", { workspace_id: "far-1", known: "m1" }],
    ]);
  });

  it("reads a file again only when it changed", async () => {
    const file = { path: "a.md", content: "one", is_binary: false, size_bytes: 3, truncated: false };
    invoke.mockResolvedValueOnce({ mark: "f1", file });
    const first = await readWorkspaceFileForViewer("far-2", "a.md");
    invoke.mockResolvedValueOnce({ mark: "f1" });
    expect(await readWorkspaceFileForViewer("far-2", "a.md")).toBe(first);
    invoke.mockResolvedValueOnce({ mark: "f2", file: { ...file, content: "two" } });
    expect((await readWorkspaceFileForViewer("far-2", "a.md")).content).toBe("two");
    expect(asked()[2][2]).toEqual({ workspace_id: "far-2", relative_path: "a.md", known: "f1" });
  });

  it("lets go of what was looked at longest ago when it gets much", async () => {
    const read = async (path: string) => {
      invoke.mockReset().mockImplementation(async (_, { params }) =>
        params.known
          ? { mark: params.known }
          : { mark: path, file: { path, content: "x".repeat(1_500_000) } },
      );
      await readWorkspaceFileForViewer("far-4", path);
      return invoke.mock.calls[0][1].params.known !== undefined;
    };
    for (const path of ["a", "b", "a", "c"]) await read(path);
    expect([await read("a"), await read("c"), await read("b")]).toEqual([true, true, false]);
  });

  it("says in words what does not work", async () => {
    invoke.mockRejectedValueOnce("Unknown method: list_workspace_files");
    await expect(listWorkspaceFiles("far-3")).rejects.toThrow(/Update Owlroom/);
    invoke.mockRejectedValueOnce("WORKSPACE_FILE_NOT_FOUND");
    await expect(readWorkspaceFileBytes("far-3", "gone.png")).rejects.toThrow(/not there any more/);
  });
});

it("reads the files of this machine here", async () => {
  invoke.mockResolvedValue([]);
  await listWorkspaceFiles("near");
  await listFileNames("near");
  expect(invoke.mock.calls).toEqual([
    ["list_workspace_files", { workspaceId: "near" }],
    ["list_workspace_files", { workspaceId: "near", namesOnly: true }],
  ]);
});
