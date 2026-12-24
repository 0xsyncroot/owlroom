import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const sendRemoteCommand = vi.fn();
const invoke = vi.fn();

vi.mock("./remote", () => ({
  sendRemoteCommand: (...args: unknown[]) => sendRemoteCommand(...args),
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
  Channel: class {
    onmessage: (message: unknown) => void = () => {};
  },
}));

import {
  createOrderedWriter,
  createOutputCursor,
  decodeSessionFrame,
  leaveClaudeSession,
  listClaudeSessions,
  openClaudeSession,
  sessionOutputChannel,
  setClaudeSessionShared,
  writeClaudeSession,
  type SessionFrame,
} from "./claudeSession";
import { setRemoteRoutingResolver } from "./remoteRouting";

function frame(kind: number, value: bigint, text = ""): ArrayBuffer {
  const body = new TextEncoder().encode(text);
  const out = new Uint8Array(9 + body.length);
  out[0] = kind;
  new DataView(out.buffer).setBigInt64(1, value, true);
  out.set(body, 9);
  return out.buffer;
}
const text = (bytes: Uint8Array | null) => (bytes ? new TextDecoder().decode(bytes) : null);
const decoded = (raw: ArrayBuffer) =>
  decodeSessionFrame(raw) as Exclude<SessionFrame, { kind: "exit" }>;

describe("decodeSessionFrame", () => {
  it("reads output, snapshots and exits", () => {
    expect(decoded(frame(0, 5n, "hello"))).toMatchObject({ kind: "data", offset: 5 });
    expect(text(decoded(frame(0, 5n, "hello")).bytes)).toBe("hello");
    expect(decoded(frame(1, 300n, "é"))).toMatchObject({ kind: "snapshot", offset: 300, reset: false });
    expect(decoded(frame(2, 300n))).toMatchObject({ kind: "snapshot", reset: true });
    expect(decodeSessionFrame(frame(3, 2n))).toEqual({ kind: "exit", code: 2 });
    expect(decodeSessionFrame(frame(3, -1n))).toEqual({ kind: "exit", code: null });
  });

  it("reads offsets past 4 GB", () => {
    expect(decoded(frame(0, 6_000_000_000n, "x")).offset).toBe(6_000_000_000);
  });

  it("accepts a view into a larger buffer and a plain array", () => {
    const bytes = new Uint8Array(frame(0, 2n, "ok"));
    const larger = new Uint8Array(bytes.length + 7);
    larger.set(bytes, 7);
    expect(text((decodeSessionFrame(larger.subarray(7)) as { bytes: Uint8Array }).bytes)).toBe("ok");
    expect(text((decodeSessionFrame([...bytes]) as { bytes: Uint8Array }).bytes)).toBe("ok");
  });

  it("ignores short and unknown messages", () => {
    expect(decodeSessionFrame(new ArrayBuffer(3))).toBeNull();
    expect(decodeSessionFrame(frame(9, 0n))).toBeNull();
  });

  it("delivers decoded frames from a channel", () => {
    const seen: SessionFrame[] = [];
    const channel = sessionOutputChannel((f) => seen.push(f));
    channel.onmessage(frame(3, 0n));
    channel.onmessage(frame(9, 0n));
    expect(seen).toEqual([{ kind: "exit", code: 0 }]);
  });
});

describe("createOutputCursor", () => {
  it("skips output the snapshot already drew, and cuts a chunk that overlaps it", () => {
    const next = createOutputCursor();
    expect(text(next(decoded(frame(1, 10n, "0123456789"))))).toBe("0123456789");
    expect(next(decoded(frame(0, 8n, "567")))).toBeNull();
    expect(text(next(decoded(frame(0, 12n, "89ab"))))).toBe("ab");
    expect(text(next(decoded(frame(0, 13n, "c"))))).toBe("c");
  });

  it("starts again from a later snapshot", () => {
    const next = createOutputCursor();
    next(decoded(frame(0, 3n, "abc")));
    expect(text(next(decoded(frame(2, 50n, "screen"))))).toBe("screen");
    expect(next(decoded(frame(0, 40n, "old")))).toBeNull();
    expect(text(next(decoded(frame(0, 53n, "new"))))).toBe("new");
  });
});

describe("createOrderedWriter", () => {
  function slowWriter() {
    const sent: string[] = [];
    const release: { ok: () => void; fail: (e: unknown) => void }[] = [];
    let inFlight = 0;
    let most = 0;
    const writer = createOrderedWriter((data) => {
      sent.push(data);
      inFlight += 1;
      most = Math.max(most, inFlight);
      return new Promise<void>((resolve, reject) => {
        const done = (run: () => void) => () => {
          inFlight -= 1;
          run();
        };
        release.push({ ok: done(resolve), fail: (e) => done(() => reject(e))() });
      });
    });
    return { writer, sent, release, most: () => most };
  }

  it("keeps one write in flight and joins the keys typed meanwhile", async () => {
    const { writer, sent, release, most } = slowWriter();
    const first = writer.write("a");
    const rest = Promise.all(["b", "c", "d"].map((k) => writer.write(k)));
    expect(sent).toEqual(["a"]);
    release[0].ok();
    await first;
    expect(sent).toEqual(["a", "bcd"]);
    release[1].ok();
    await rest;
    expect(most()).toBe(1);
  });

  it("delivers a 200 KB paste and the keys around it in order", async () => {
    const paste = Array.from({ length: 200 * 1024 }, (_, i) => String.fromCharCode(97 + (i % 26))).join("");
    let arrived = "";
    const writer = createOrderedWriter(async (data) => {
      await new Promise((resolve) => setTimeout(resolve, data.length % 3));
      arrived += data;
    });
    const writes: Promise<void>[] = [writer.write("<")];
    for (let i = 0; i < paste.length; i += 1024) writes.push(writer.write(paste.slice(i, i + 1024)));
    writes.push(writer.write(">"));
    await Promise.all(writes);
    expect(arrived.length).toBe(paste.length + 2);
    expect(arrived === `<${paste}>`).toBe(true);
  });

  it("drops what was queued behind a failed write, then works again", async () => {
    const { writer, sent, release } = slowWriter();
    const first = writer.write("a");
    const second = writer.write("b");
    release[0].fail("gone");
    await expect(first).rejects.toBe("gone");
    await expect(second).rejects.toBe("gone");
    const third = writer.write("c");
    expect(sent).toEqual(["a", "c"]);
    release[1].ok();
    await third;
  });
});

describe("session calls", () => {
  const output = { onmessage: () => {} } as unknown as Parameters<typeof openClaudeSession>[3];

  beforeEach(() => {
    sendRemoteCommand.mockReset().mockResolvedValue(null);
    invoke.mockReset().mockResolvedValue(null);
    setRemoteRoutingResolver({
      connectionForWorkspace: () => null,
      connectionForSession: (id) => (id === "far" ? "conn-1" : null),
    });
  });
  afterEach(() => {
    setRemoteRoutingResolver({
      connectionForWorkspace: () => null,
      connectionForSession: () => null,
    });
  });

  it("opens a session where it runs and passes the output channel", async () => {
    await openClaudeSession("near", 80, 24, output);
    expect(invoke).toHaveBeenCalledWith("open_claude_session", {
      chatSessionId: "near",
      cols: 80,
      rows: 24,
      onOutput: output,
    });
    await openClaudeSession("far", 80, 24, output);
    expect(sendRemoteCommand).toHaveBeenCalledWith(
      "conn-1",
      "open_claude_session",
      { chat_session_id: "far", cols: 80, rows: 24 },
      output,
    );
  });

  it("writes and leaves over the connection of the session", async () => {
    await writeClaudeSession("far", "ls\r");
    expect(sendRemoteCommand).toHaveBeenCalledWith("conn-1", "write_claude_session", {
      chat_session_id: "far",
      data: "ls\r",
    });
    await leaveClaudeSession("near");
    expect(invoke).toHaveBeenCalledWith("leave_claude_session", { chatSessionId: "near" });
  });

  it("lists nothing when the answer is empty", async () => {
    expect(await listClaudeSessions()).toEqual([]);
    expect(await listClaudeSessions("conn-1")).toEqual([]);
    expect(sendRemoteCommand).toHaveBeenCalledWith("conn-1", "list_claude_sessions", {});
  });

  it("changes sharing on this machine only", async () => {
    await setClaudeSessionShared("far", true);
    expect(invoke).toHaveBeenCalledWith("set_claude_session_shared", {
      chatSessionId: "far",
      shared: true,
    });
    expect(sendRemoteCommand).not.toHaveBeenCalled();
  });
});
