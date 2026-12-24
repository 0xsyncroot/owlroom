import type { CSSProperties } from "react";
import { useAppStore } from "../../stores/useAppStore";
import { personStyle } from "../human-team/personColor";
import { useHostName } from "../human-team/useTeam";

export interface Machine {
  /** "Hung · DESKTOP-7F3K2", or the machine alone while nobody told a name. */
  label: string;
  /** Sets `--person` to its colour: no two machines share one. */
  style: CSSProperties;
}

/** A paired machine as every place names it. */
export function useMachine(connectionId: string): Machine {
  const at = useAppStore((s) => s.remoteConnections.findIndex((c) => c.id === connectionId));
  const name = useAppStore((s) => s.remoteConnections[at]?.name);
  const host = useHostName(connectionId);
  return { label: [host, name].filter(Boolean).join(" · "), style: personStyle(at) };
}
