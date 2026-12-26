import { Channel, invoke } from "@tauri-apps/api/core";
import type { ChatSession } from "../../types/chat";
import type {
  CoworkIdentity,
  LiveClaudeSession,
  OpenClaudeSessionReply,
  SentPrompt,
  SessionAgent,
  SessionAgents,
} from "../../types/claudeSession";
import { sendRemoteCommand } from "./remote";
import { remoteConnectionForSession, viaSession } from "./remoteRouting";

// -- Terminal output -------------------------------------------------------

/** What a binary Channel hands over: raw bytes. An `ArrayBuffer` in the app;
 *  Tauri may fall back to a plain array for very small messages. */
export type RawFrame = ArrayBuffer | ArrayBufferView | number[];

export type SessionFrame =
  /** `offset` is the position just after the last byte. */
  | { kind: "data"; offset: number; bytes: Uint8Array }
  /** The screen so far. `reset`: clear the terminal before drawing it. */
  | { kind: "snapshot"; offset: number; bytes: Uint8Array; reset: boolean }
  /** Null when the exit code is unknown. */
  | { kind: "exit"; code: number | null };

const FRAME_HEADER = 9;

function asBytes(raw: RawFrame): Uint8Array {
  if (Array.isArray(raw)) return Uint8Array.from(raw);
  if (ArrayBuffer.isView(raw)) {
    return new Uint8Array(raw.buffer, raw.byteOffset, raw.byteLength);
  }
  return new Uint8Array(raw);
}

/** Decode one output message: a kind byte, eight little-endian bytes, then
 *  the terminal bytes (a view, not a copy). Null for anything else. */
export function decodeSessionFrame(raw: RawFrame): SessionFrame | null {
  const all = asBytes(raw);
  if (all.byteLength < FRAME_HEADER) return null;
  const view = new DataView(all.buffer, all.byteOffset, all.byteLength);
  const bytes = all.subarray(FRAME_HEADER);
  switch (all[0]) {
    case 0:
      return { kind: "data", offset: Number(view.getBigUint64(1, true)), bytes };
    case 1:
    case 2:
      return {
        kind: "snapshot",
        offset: Number(view.getBigUint64(1, true)),
        bytes,
        reset: all[0] === 2,
      };
    case 3: {
      const code = Number(view.getBigInt64(1, true));
      return { kind: "exit", code: code === -1 ? null : code };
    }
    default:
      return null;
  }
}

/** Drops output that a snapshot already drew. Returns the new bytes of a
 *  frame, or null when all of them were shown. */
export function createOutputCursor(): (
  frame: Exclude<SessionFrame, { kind: "exit" }>,
) => Uint8Array | null {
  let shown = 0;
  return (frame) => {
    if (frame.kind === "snapshot") {
      shown = frame.offset;
      return frame.bytes;
    }
    if (frame.offset <= shown) return null;
    const start = frame.offset - frame.bytes.length;
    const fresh = start < shown ? frame.bytes.subarray(shown - start) : frame.bytes;
    shown = frame.offset;
    return fresh;
  };
}

/** A Channel that decodes each message and hands it to `onFrame`. */
export function sessionOutputChannel(onFrame: (frame: SessionFrame) => void): Channel<RawFrame> {
  const channel = new Channel<RawFrame>();
  channel.onmessage = (raw) => {
    const frame = decodeSessionFrame(raw);
    if (frame) onFrame(frame);
  };
  return channel;
}

// -- Terminal input --------------------------------------------------------

export interface OrderedWriter {
  /** Queue text. Resolves once it was delivered. When a write fails, the
   *  text queued behind it is dropped with it: half a paste arriving after
   *  a gap would be worse than none. */
  write(data: string): Promise<void>;
}

/** One write in flight at a time; what is typed meanwhile joins the next
 *  one, so keys arrive in order however slow the connection is. */
export function createOrderedWriter(send: (data: string) => Promise<void>): OrderedWriter {
  let pending = "";
  let waiting: { resolve: () => void; reject: (error: unknown) => void }[] = [];
  let busy = false;

  async function drain(): Promise<void> {
    busy = true;
    while (waiting.length > 0) {
      const data = pending;
      const batch = waiting;
      pending = "";
      waiting = [];
      try {
        await send(data);
        for (const entry of batch) entry.resolve();
      } catch (error) {
        const dropped = [...batch, ...waiting];
        pending = "";
        waiting = [];
        for (const entry of dropped) entry.reject(error);
      }
    }
    busy = false;
  }

  return {
    write(data) {
      if (data.length === 0) return Promise.resolve();
      pending += data;
      return new Promise((resolve, reject) => {
        waiting.push({ resolve, reject });
        if (!busy) void drain();
      });
    },
  };
}

/** One writer per session for the whole window, so leaving a session and
 *  coming back can't put two writes in flight. */
const writers = new Map<string, OrderedWriter>();

export function writeClaudeSession(chatSessionId: string, data: string): Promise<void> {
  let writer = writers.get(chatSessionId);
  if (!writer) {
    writer = createOrderedWriter((text) =>
      viaSession<void>(chatSessionId, "write_claude_session", { data: text }, () =>
        invoke("write_claude_session", { chatSessionId, data: text }),
      ),
    );
    writers.set(chatSessionId, writer);
  }
  return writer.write(data);
}

// -- Session calls ---------------------------------------------------------

/** Open the session's terminal, starting Claude when it isn't running.
 *  The screen so far is the first message on `onOutput`. */
export async function openClaudeSession(
  chatSessionId: string,
  cols: number,
  rows: number,
  onOutput: Channel<RawFrame>,
): Promise<OpenClaudeSessionReply> {
  const connectionId = remoteConnectionForSession(chatSessionId);
  if (connectionId) {
    return (await sendRemoteCommand(
      connectionId,
      "open_claude_session",
      { chat_session_id: chatSessionId, cols, rows },
      onOutput,
    )) as OpenClaudeSessionReply;
  }
  return invoke("open_claude_session", { chatSessionId, cols, rows, onOutput });
}

/** Take part in a session without its terminal: the same, but `onOutput` only
 *  gets the exit code. This and `openClaudeSession` replace each other. The
 *  size is for a machine that doesn't know this yet. */
export async function joinClaudeSession(
  chatSessionId: string,
  { cols, rows }: { cols: number; rows: number },
  onOutput: Channel<RawFrame>,
): Promise<OpenClaudeSessionReply> {
  const connectionId = remoteConnectionForSession(chatSessionId);
  if (connectionId) {
    return (await sendRemoteCommand(
      connectionId,
      "open_claude_session",
      { chat_session_id: chatSessionId, cols, rows, output: false },
      onOutput,
    )) as OpenClaudeSessionReply;
  }
  return invoke("open_claude_session", { chatSessionId, cols, rows, output: false, onOutput });
}

/** Stop watching. Claude keeps running. */
export function leaveClaudeSession(chatSessionId: string): Promise<void> {
  return viaSession(chatSessionId, "leave_claude_session", {}, () =>
    invoke("leave_claude_session", { chatSessionId }),
  );
}

/** Tell the machine that runs the session how much room this window has. */
export function resizeClaudeSession(
  chatSessionId: string,
  cols: number,
  rows: number,
): Promise<void> {
  return viaSession(chatSessionId, "resize_claude_session", { cols, rows }, () =>
    invoke("resize_claude_session", { chatSessionId, cols, rows }),
  );
}

/** End Claude for everyone. */
export function stopClaudeSession(chatSessionId: string, withChildren = false): Promise<void> {
  // Left out when not asked for: an older host doesn't know it.
  const more = withChildren ? { withChildren } : {};
  return viaSession(
    chatSessionId,
    "stop_claude_session",
    withChildren ? { with_children: true } : {},
    () => invoke("stop_claude_session", { chatSessionId, ...more }),
  );
}

/** A new session that goes on from the conversation so far. Only on this
 *  machine. Rejects with `NOTHING_TO_FORK` while there is none. */
export function forkClaudeSession(chatSessionId: string): Promise<ChatSession> {
  return invoke("fork_claude_session", { chatSessionId });
}

/** Running sessions on this machine, or the shared ones on a paired one. */
export async function listClaudeSessions(
  connectionId: string | null = null,
): Promise<LiveClaudeSession[]> {
  const sessions = connectionId
    ? ((await sendRemoteCommand(connectionId, "list_claude_sessions", {})) as
        | LiveClaudeSession[]
        | null)
    : await invoke<LiveClaudeSession[] | null>("list_claude_sessions");
  return sessions ?? [];
}

/** Entries `listSentPrompts` returns at most. */
export const SENT_PROMPTS_PAGE = 100;

/** What was written to Claude in this session, oldest first: the newest
 *  page, or the one before the entry `beforeId`. Also works for a session
 *  of this machine that isn't running. */
export async function listSentPrompts(
  chatSessionId: string,
  beforeId?: number,
): Promise<SentPrompt[]> {
  const limit = SENT_PROMPTS_PAGE;
  const prompts = await viaSession<SentPrompt[] | null>(
    chatSessionId,
    "list_claude_session_prompts",
    { before_id: beforeId, limit },
    () => invoke("list_claude_session_prompts", { chatSessionId, beforeId, limit }),
  );
  return prompts ?? [];
}

/** Let paired machines watch and type, or make them leave. Only the machine
 *  that runs the session can do this. Null when Claude isn't running. */
export function setClaudeSessionShared(
  chatSessionId: string,
  shared: boolean,
): Promise<LiveClaudeSession | null> {
  return invoke("set_claude_session_shared", { chatSessionId, shared });
}

export function getCoworkIdentity(): Promise<CoworkIdentity | null> {
  return invoke("get_cowork_identity");
}

/** Without an `emoji` the one from before stays. */
export function setCoworkIdentity(
  name: string,
  role: string,
  emoji?: string,
): Promise<CoworkIdentity | null> {
  return invoke("set_cowork_identity", { name, role, emoji });
}

// -- Which agent holds it --------------------------------------------------

/** Who can hold a session of this machine. */
export function getSessionAgents(chatSessionId: string): Promise<SessionAgents> {
  return invoke("get_session_agents", { chatSessionId });
}

/** Hand a session of this machine to `agent`. Ends the one that runs; the next
 *  start of the session is with the new one. Fails with `AGENT_IS_BUSY:…` when
 *  something would be lost, unless `stopWork`. */
export function switchSessionAgent(
  chatSessionId: string,
  agent: SessionAgent,
  stopWork: boolean,
): Promise<void> {
  return invoke("switch_session_agent", { chatSessionId, agent, stopWork });
}
