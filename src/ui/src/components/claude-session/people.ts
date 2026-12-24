import type { TFunction } from "i18next";
import {
  LOCAL_VIEWER,
  type ClaudeSessionEntry,
  type SessionViewer,
} from "../../types/claudeSession";
import type { AppState } from "../../stores/useAppStore";

const MAX_NAME_LENGTH = 40;

/** A name or role as others will see it: one line, no control characters,
 *  at most 40 characters. The host applies the same rule. */
export function cleanPersonText(value: string): string {
  return Array.from(value.replace(/\p{Cc}+/gu, " ").trim())
    .slice(0, MAX_NAME_LENGTH)
    .join("")
    .trim();
}

/** "Mai - BA", or the name alone without a role. */
export function personLabel(person: Pick<SessionViewer, "name" | "role">): string {
  return person.role ? `${person.name} - ${person.role}` : person.name;
}

/** The same for a person whose machine may not have said who they are. */
export function anyPersonLabel(
  t: TFunction<"chat">,
  person: Pick<SessionViewer, "name" | "role">,
): string {
  return personLabel({ ...person, name: person.name.trim() || t("claude_unknown_person") });
}

/** This window's id among a session's viewers. */
export function ownViewerId(
  s: Pick<AppState, "claudeViewerIds" | "coworkIdentity">,
  session: ClaudeSessionEntry,
): string | null {
  if (session.connectionId === null) return LOCAL_VIEWER;
  const known = s.claudeViewerIds[session.connectionId];
  if (known) return known;
  // A host that doesn't say which viewer we are: go by the name we gave.
  const me = s.coworkIdentity;
  if (!me) return null;
  const name = me.name || me.machine_name;
  return session.viewers.find((v) => v.name === name && v.role === me.role)?.id ?? null;
}

/** Everyone watching except this window. */
export function otherViewers(session: ClaudeSessionEntry, ownId: string | null): SessionViewer[] {
  return session.viewers.filter((viewer) => viewer.id !== ownId);
}
