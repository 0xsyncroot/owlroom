import type { AppState } from "../../stores/useAppStore";
import type { ClaudePerson } from "../../types/claudeSession";

type Sessions = Pick<AppState, "claudeSessions">;

/** Everybody that one of these sessions waits for, each once. */
export function waitingForIn(s: Sessions, sessionIds: readonly string[]): ClaudePerson[] {
  const people = new Map<string, ClaudePerson>();
  for (const id of sessionIds) {
    for (const person of s.claudeSessions[id]?.waiting_for ?? []) {
      people.set(`${person.name}\n${person.role}`, person);
    }
  }
  return [...people.values()];
}

/** The same as one string: a row that selects it renders for its own news
 *  only. */
export function waitingKey(s: Sessions, sessionIds: readonly string[]): string {
  const people = waitingForIn(s, sessionIds);
  return people.length === 0
    ? ""
    : JSON.stringify(people.map(({ name, role, color }) => ({ name, role, color })));
}

export function peopleOf(key: string): ClaudePerson[] {
  return key ? (JSON.parse(key) as ClaudePerson[]) : [];
}
