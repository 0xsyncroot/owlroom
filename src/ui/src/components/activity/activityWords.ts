import type { TFunction } from "i18next";
import { ACTIVITY_KINDS, type Activity, type ActivityKind } from "../../types/claudeActivity";
import { personLabel } from "../claude-session/people";

type T = TFunction<["panel", "chat"]>;

/** A message needs no verb, and a newer machine's kind has none here. */
function hasVerb(kind: string): kind is Exclude<ActivityKind, "message"> {
  return kind !== "message" && (ACTIVITY_KINDS as readonly string[]).includes(kind);
}

/** "approved the plan", or null where the text says it all. */
export function activityVerb(t: T, entry: Activity): string | null {
  const { kind, detail } = entry;
  // Claude has a question, a person a message.
  if (kind === "tag" && detail) {
    return isClaude(entry)
      ? t("panel:did_ask_people", { people: detail })
      : t("panel:did_tag_people", { people: detail });
  }
  return hasVerb(kind) ? t(`panel:did_${kind}`) : null;
}

function isClaude({ who }: Pick<Activity, "who">): boolean {
  return who !== null && who.name === "Claude" && who.role === "" && !who.from_host;
}

/** "Mai - BA", "Claude", "Unknown". */
export function activityName(t: T, { who }: Pick<Activity, "who">): string {
  return personLabel({
    name: who?.name.trim() || t("chat:claude_unknown_person"),
    role: who?.role ?? "",
  });
}
