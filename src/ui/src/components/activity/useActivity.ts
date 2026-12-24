import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { listSentPrompts, SENT_PROMPTS_PAGE } from "../../services/tauri/claudeSession";
import { listClaudeActivity } from "../../services/tauri/claudeTeam";
import { remoteConnectionForSession } from "../../services/tauri/remoteRouting";
import { useAppStore } from "../../stores/useAppStore";
import type { ActivityAdded, ActivityPage } from "../../types/claudeActivity";
import { isMissingOnHost } from "../claude-session/openError";
import {
  fromSentPrompt,
  withEntry,
  withNewestPage,
  withOlderPage,
  type ActivityLog,
} from "./activityLog";

export interface ActivityHistory {
  /** Null until the first page is there. */
  log: ActivityLog | null;
  /** `old-peer`: the machine that runs the session has no history to give. */
  problem: "failed" | "old-peer" | null;
  loadingOlder: boolean;
  loadOlder: () => void;
  retry: () => void;
  /** The machine remembers only what was written. */
  onlyMessages: boolean;
}

async function messagesOnly(sessionId: string, before?: string): Promise<ActivityPage> {
  const prompts = await listSentPrompts(sessionId, before === undefined ? undefined : Number(before));
  return {
    entries: prompts.map((prompt) => fromSentPrompt(sessionId, prompt)),
    more: prompts.length >= SENT_PROMPTS_PAGE,
  };
}

/** Whether an event is about this session, or one that it opened. */
function isAbout(sessionId: string, withChildren: boolean, event: ActivityAdded): boolean {
  if ((event.remote_connection_id ?? null) !== remoteConnectionForSession(sessionId)) return false;
  if (event.chat_session_id === sessionId) return true;
  if (!withChildren) return false;
  return Object.values(useAppStore.getState().sessionsByWorkspace).some((sessions) =>
    sessions.some((s) => s.id === event.chat_session_id && s.parent_session_id === sessionId),
  );
}

/** What happened in a session and who did it. `latest` changes whenever
 *  something was written; a machine that doesn't tell of new entries is asked
 *  again then. */
export function useActivity(
  sessionId: string,
  withChildren: boolean,
  latest: number | null,
): ActivityHistory {
  const [log, setLog] = useState<ActivityLog | null>(null);
  const [problem, setProblem] = useState<ActivityHistory["problem"]>(null);
  const [onlyMessages, setOnlyMessages] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [loadingOlder, setLoadingOlder] = useState(false);
  const olderAsked = useRef(false);

  const [shown, setShown] = useState(withChildren);
  if (shown !== withChildren) {
    setShown(withChildren);
    setLog(null);
  }

  const page = useCallback(
    async (before?: string): Promise<ActivityPage> => {
      if (onlyMessages) return messagesOnly(sessionId, before);
      return listClaudeActivity(sessionId, withChildren, before);
    },
    [sessionId, withChildren, onlyMessages],
  );

  const again = onlyMessages ? latest : null;
  useEffect(() => {
    let stale = false;
    page().then(
      (newest) => {
        if (stale) return;
        setLog((now) => withNewestPage(now, newest));
        setProblem(null);
      },
      (error) => {
        if (stale) return;
        const missing = isMissingOnHost(error);
        if (missing && !onlyMessages) {
          setOnlyMessages(true);
          return;
        }
        if (!missing) console.error("[activity] load", error);
        setProblem(missing ? "old-peer" : "failed");
      },
    );
    return () => {
      stale = true;
    };
  }, [page, onlyMessages, again, attempt]);

  useEffect(() => {
    const listeners = [
      listen<ActivityAdded>("claude-session-activity", ({ payload }) => {
        if (!isAbout(sessionId, withChildren, payload)) return;
        setLog((now) => now && withEntry(now, payload.entry));
      }),
      listen<{ connection_id: string }>("remote-events-lost", ({ payload }) => {
        if (payload.connection_id === remoteConnectionForSession(sessionId)) {
          setAttempt((n) => n + 1);
        }
      }),
    ];
    return () => {
      for (const listener of listeners) void listener.then((unlisten) => unlisten());
    };
  }, [sessionId, withChildren]);

  const before = log?.hasOlder ? log.entries[0]?.id : undefined;
  const loadOlder = useCallback(() => {
    if (before === undefined || olderAsked.current) return;
    olderAsked.current = true;
    setLoadingOlder(true);
    page(before)
      .then(
        (older) => {
          setLog((now) => withOlderPage(now, before, older));
          setProblem(null);
        },
        (error) => {
          console.error("[activity] load older", error);
          setProblem("failed");
        },
      )
      .finally(() => {
        olderAsked.current = false;
        setLoadingOlder(false);
      });
  }, [page, before]);

  const retry = useCallback(() => {
    setProblem(null);
    setAttempt((n) => n + 1);
  }, []);

  return { log, problem, loadingOlder, loadOlder, retry, onlyMessages };
}
