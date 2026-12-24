import type { TeamMember } from "../../types/claudeTeam";

/** What a person is asked about in a lead session. */
export interface LeadPerson {
  name: string;
  about: string;
}

/** A person with a name to tag. Nobody tags themselves. */
export function peopleToAsk(team: readonly TeamMember[]): TeamMember[] {
  return team.filter((member) => !member.is_you && member.name.trim() !== "");
}

/**
 * The first message of a lead session: who to ask what, then the work as it
 * was typed. The person sees exactly this before it is sent; nothing else is
 * added.
 */
export function leadPrompt(heading: string, people: readonly LeadPerson[], work: string): string {
  const lines = people.map(({ name, about }) =>
    // One line each, whatever was pasted.
    [`@${name.trim()}`, about.replace(/\s+/g, " ").trim()].filter(Boolean).join(": "),
  );
  return [lines.length > 0 ? [heading, ...lines].join("\n") : "", work.trim()]
    .filter(Boolean)
    .join("\n\n");
}
