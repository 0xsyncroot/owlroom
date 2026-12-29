import i18n from "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { TeamMember } from "../../types/claudeTeam";

/**
 * Put the first message of a new lead into its message box: a place for the
 * request, marked so that typing replaces it, then how to share the work out.
 * The person sees all of it, changes what they like and sends it themselves.
 * The request comes first, because the first line is what lists show of it.
 */
export function fillInLeadTemplate(sessionId: string): void {
  const request = i18n.t("panel:lead_template_request");
  const store = useAppStore.getState();
  store.setChatDraft(sessionId, `${request}\n\n${i18n.t("panel:lead_template_how")}`);
  store.updateClaudePlace(sessionId, { selection: [0, request.length] });
}

type Asked = Pick<TeamMember, "name" | "role">;

const oneLine = (text: string) => text.replace(/\s+/g, " ").trim();
const POINT = "- ";
/** Without "@": that would ask them at once, before there is a question. */
const nameLine = ({ name }: Asked) => `${POINT}${oneLine(name)}`;
/** What they do is where asking them starts. The person can write more. */
const lineOf = (person: Asked) => [nameLine(person), oneLine(person.role)].filter(Boolean).join(": ");

/** Somebody with a name to tag. Nobody tags themselves. */
export function peopleToAsk(team: readonly TeamMember[]): TeamMember[] {
  return team.filter((member) => !member.is_you && member.name.trim() !== "");
}

/** The lines about people: `from` is their heading, `to` the line after the
 *  last one. Null when there are none. */
function askLines(lines: readonly string[]): { from: number; to: number } | null {
  const from = lines.indexOf(i18n.t("panel:lead_template_ask"));
  if (from < 0) return null;
  let to = from + 1;
  while (lines[to]?.startsWith(POINT)) to += 1;
  return { from, to };
}

/** Where the line of `person` is, or -1. */
function whereAsked(lines: readonly string[], person: Asked): number {
  const about = askLines(lines);
  if (!about) return -1;
  const name = nameLine(person);
  return lines.findIndex(
    (line, at) =>
      at > about.from && at < about.to && (line.trimEnd() === name || line.startsWith(`${name}:`)),
  );
}

export function isAsked(text: string, person: Asked): boolean {
  return whereAsked(text.split("\n"), person) >= 0;
}

/** `text` with a line that tells Claude to tag `person`, or without it.
 *  Everything else stays as it was written. */
export function askPerson(text: string, person: Asked, on: boolean): string {
  const lines = text.split("\n");
  const at = whereAsked(lines, person);
  if (on === at >= 0) return text;
  const about = askLines(lines);
  if (!on) {
    lines.splice(at, 1);
    // The heading goes with the last one, and the empty line behind it.
    if (about && about.to - about.from === 2) {
      lines.splice(about.from, lines[about.from + 1] === "" ? 2 : 1);
    }
    return lines.join("\n").trimEnd();
  }
  if (about) {
    lines.splice(about.to, 0, lineOf(person));
    return lines.join("\n");
  }
  const block = [i18n.t("panel:lead_template_ask"), lineOf(person)];
  const how = lines.indexOf(i18n.t("panel:lead_template_how").split("\n")[0]);
  if (how < 0) return [text.trimEnd(), block.join("\n")].filter(Boolean).join("\n\n");
  lines.splice(how, 0, ...block, "");
  return lines.join("\n");
}
