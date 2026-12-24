import {
  joinClaudeSession,
  leaveClaudeSession,
  sessionOutputChannel,
  writeClaudeSession,
} from "../../services/tauri/claudeSession";
import { useAppStore } from "../../stores/useAppStore";
import type { OpenClaudeSessionReply } from "../../types/claudeSession";
import { inSessionOrder } from "./sessionQueue";

// This window takes part in a session once, through its terminal or, while
// only the chat shows, without any output. Either way others see the person
// and Claude takes their keys.

interface Member {
  /** Who needs it now. The next one takes over without leaving in between. */
  holder: symbol;
  joined: boolean;
}
const members = new Map<string, Member>();

export interface Membership {
  joined: () => void;
  /** Claude ended: there is nothing to leave. */
  ended: () => void;
  /** Leave, unless somebody else here took over. Claude keeps running. */
  release: () => void;
}

/** Call it before the join, and at once: see `release`. */
export function holdMembership(sessionId: string): Membership {
  const holder = Symbol(sessionId);
  members.set(sessionId, { holder, joined: members.get(sessionId)?.joined ?? false });
  const mine = () => {
    const member = members.get(sessionId);
    return member?.holder === holder ? member : null;
  };
  const set = (joined: boolean) => {
    // Also for the one who took over: its own call comes after this one.
    const member = members.get(sessionId);
    if (member) member.joined = joined;
  };
  return {
    joined: () => set(true),
    ended: () => {
      if (mine()) set(false);
    },
    release: () => {
      inSessionOrder(sessionId, async () => {
        const member = mine();
        if (!member) return;
        members.delete(sessionId);
        if (member.joined) await leaveClaudeSession(sessionId);
      }).catch(() => {
        // Claude ended, or the machine is gone: nothing to leave.
      });
    },
  };
}

/** What the answer to a join tells. `before`: the session as it was then. */
export function takeJoinReply(
  sessionId: string,
  workspaceId: string,
  before: unknown,
  reply: OpenClaudeSessionReply,
): void {
  const state = useAppStore.getState();
  const connectionId =
    state.workspaces.find((w) => w.id === workspaceId)?.remote_connection_id ?? null;
  if (connectionId && reply.viewer_id) state.setClaudeViewerId(connectionId, reply.viewer_id);
  // An event may have brought something newer than the reply.
  if (state.claudeSessions[sessionId] === before) {
    state.applyClaudeSessionChanged({ ...reply.session, remote_connection_id: connectionId });
  }
}

const ESCAPE = "\x1b";

/** Press Escape in a session. Claude takes keys only from its members. */
export function interruptClaude(sessionId: string): Promise<void> {
  if (members.get(sessionId)?.joined) return writeClaudeSession(sessionId, ESCAPE);
  return inSessionOrder(sessionId, async () => {
    if (members.get(sessionId)?.joined) return writeClaudeSession(sessionId, ESCAPE);
    const session = useAppStore.getState().claudeSessions[sessionId];
    // It ended meanwhile: joining would start it again.
    if (!session) return;
    await joinClaudeSession(sessionId, session, sessionOutputChannel(() => {}));
    try {
      await writeClaudeSession(sessionId, ESCAPE);
    } finally {
      await leaveClaudeSession(sessionId);
    }
  });
}
