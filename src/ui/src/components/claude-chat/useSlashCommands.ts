import { useCallback, useEffect, useMemo, useState } from "react";
import { listSlashCommands, recordSlashCommandUsage, type SlashCommand } from "../../services/tauri";
import { useAppStore } from "../../stores/useAppStore";
import type { SessionAgent } from "../../types/claudeSession";

/** Commands that only the app's own chat has. */
const APP_ONLY = new Set(["factory"]);
const NONE: SlashCommand[] = [];

interface SlashCommands {
  list: SlashCommand[];
  /** Read them again: skills come and go while a session is open. */
  reload: () => void;
  used: (command: SlashCommand) => void;
}

/** What the agent of a session can be asked for by name: the commands and
 *  skills of Claude Code, or the skills of Codex. */
export function useSlashCommands(
  workspaceId: string,
  sessionId: string,
  projectPath: string | undefined,
  agent: SessionAgent,
): SlashCommands {
  const [found, setFound] = useState<{ all: SlashCommand[]; by: () => void } | null>(null);
  const refreshToken = useAppStore((s) => s.pluginRefreshToken);
  const reload = useCallback(async () => {
    if (agent === "antigravity") return;
    try {
      const all = await listSlashCommands(projectPath, workspaceId, sessionId);
      // A session stays usable without its list.
      setFound({ all: all ?? NONE, by: reload });
    } catch (error) {
      console.error("Failed to load slash commands:", error);
    }
  }, [projectPath, workspaceId, sessionId, agent]);
  useEffect(() => {
    // Codex has to be started for its list. That waits until somebody asks.
    if (agent === "claude") void reload();
  }, [reload, agent, refreshToken]);
  const list = useMemo(() => {
    // Not one that was read for another session or agent.
    if (found?.by !== reload) return NONE;
    // For a session on another machine this one can only name Claude Code's own.
    const isTheirs = (c: SlashCommand) => (c.source === "codex") === (agent === "codex");
    return found.all.filter((c) => isTheirs(c) && !APP_ONLY.has(c.name));
  }, [found, reload, agent]);
  return {
    list,
    reload: () => void reload(),
    used: ({ name }) => {
      if (agent !== "claude") return;
      void recordSlashCommandUsage(workspaceId, name)
        .then(reload)
        .catch((error) => console.error("Failed to record slash command usage:", error));
    },
  };
}
