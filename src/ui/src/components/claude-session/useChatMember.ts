import { useLayoutEffect } from "react";
import { joinClaudeSession, sessionOutputChannel } from "../../services/tauri/claudeSession";
import { useAppStore } from "../../stores/useAppStore";
import { waitForWorkspaceEnvironment } from "../terminal/terminalTabActions";
import { holdMembership, takeJoinReply } from "./membership";
import { classifyOpenError } from "./openError";
import { inSessionOrder } from "./sessionQueue";

/** For a machine that would take the size of somebody without a terminal. */
const NO_TERMINAL = { cols: 120, rows: 40 };

interface ChatMemberArgs {
  sessionId: string;
  workspaceId: string;
  isRemote: boolean;
  /** The chat is in front, and the person stays. */
  wanted: boolean;
  /** Counts the runs of Claude: each one is joined anew. */
  run: number;
}

/** Take part in a session while its chat shows, starting Claude when it
 *  isn't running. What it prints stays where it runs. */
export function useChatMember({ sessionId, workspaceId, isRemote, wanted, run }: ChatMemberArgs) {
  // Before the terminal that goes in the same change has left.
  useLayoutEffect(() => {
    if (!wanted) return;
    let gone = false;
    const membership = holdMembership(sessionId);
    const join = async () => {
      if (!isRemote) await waitForWorkspaceEnvironment(workspaceId);
      if (gone) return;
      const before = useAppStore.getState().claudeSessions[sessionId];
      const channel = sessionOutputChannel((frame) => {
        // An older machine sends its output anyway.
        if (gone || frame.kind !== "exit") return;
        membership.ended();
        useAppStore.getState().endClaudeSession(sessionId, { kind: "exited", code: frame.code });
      });
      const reply = await joinClaudeSession(sessionId, before ?? NO_TERMINAL, channel);
      membership.joined();
      takeJoinReply(sessionId, workspaceId, before, reply);
    };
    inSessionOrder(sessionId, join).catch((error) => {
      if (gone) return;
      membership.ended();
      useAppStore.getState().endClaudeSession(sessionId, classifyOpenError(error, isRemote));
    });
    return () => {
      gone = true;
      membership.release();
    };
  }, [sessionId, workspaceId, isRemote, wanted, run]);
}
