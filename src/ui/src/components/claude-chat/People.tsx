import { createContext, useContext, useMemo, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { Element, ElementContent, Root } from "hast";
import type { ClaudeChatEntry } from "../../types/claudeChat";
import type { TeamMember } from "../../types/claudeTeam";
import { personColor, personStyle } from "../human-team/personColor";
import { findTags } from "./teamTags";
import styles from "./People.module.css";

/** Somebody whose `@Name` stands out in a conversation. */
export interface Person {
  name: string;
  color: number | null;
}

const PeopleContext = createContext<readonly Person[]>([]);

export const usePeople = () => useContext(PeopleContext);

/** By what is in them, so that the text drawn with them can be used again when
 *  somebody comes back to a conversation. */
const knownPeople = new Map<string, readonly Person[]>();
const MOST_KNOWN = 50;

function peopleFor(key: string): readonly Person[] {
  const known = knownPeople.get(key);
  if (known) return known;
  const people = (JSON.parse(key) as [string, number | null][]).map(([name, color]) => ({ name, color }));
  if (knownPeople.size >= MOST_KNOWN) knownPeople.delete(knownPeople.keys().next().value!);
  knownPeople.set(key, people);
  return people;
}

/** The people a conversation can be about: who is there now, and who wrote in
 *  it. The same array as long as they are the same. */
export function usePeopleOf(team: TeamMember[], entries: ClaudeChatEntry[]): readonly Person[] {
  const key = useMemo(() => {
    const people = new Map<string, number | null>();
    for (const { name, color } of team) if (name) people.set(name, color);
    for (const entry of entries) {
      const name = entry.kind === "prompt" ? entry.sender?.name : null;
      if (name && !people.has(name)) people.set(name, null);
    }
    return JSON.stringify([...people].sort(([a], [b]) => (a < b ? -1 : 1)));
  }, [team, entries]);
  return peopleFor(key);
}

export function PeopleProvider({ people, children }: { people: readonly Person[]; children: ReactNode }) {
  return <PeopleContext.Provider value={people}>{children}</PeopleContext.Provider>;
}

export const namesOf = (people: readonly { name: string }[]) => people.map(({ name }) => name);

/** Plain words, with the people tagged in them in their colours. */
export function TaggedText({ text }: { text: string }) {
  const people = usePeople();
  const tags = findTags(text, namesOf(people));
  if (tags.length === 0) return text;
  let from = 0;
  const parts: ReactNode[] = [];
  for (const tag of tags) {
    const { name, color } = people[tag.who];
    parts.push(
      text.slice(from, tag.from),
      <span key={tag.from} className={styles.tag} style={personStyle(color)}>
        @{name}
      </span>,
    );
    from = tag.to;
  }
  return [...parts, text.slice(from)];
}

const PLAIN = new Set(["code", "pre", "a", "script", "style"]);

export type TagPlugin = () => (tree: Root) => void;
const plugins = new WeakMap<readonly Person[], Map<string, TagPlugin>>();

/** The same in Markdown: a rehype plugin, null while there is nobody. One for
 *  the same people. */
export function useTagPlugin(): TagPlugin | null {
  const people = usePeople();
  const { t } = useTranslation("chat");
  if (people.length === 0) return null;
  const heading = t("claude_chat_question");
  const known = plugins.get(people) ?? new Map<string, TagPlugin>();
  plugins.set(people, known);
  const plugin = known.get(heading) ?? tagPlugin(people, heading);
  known.set(heading, plugin);
  return plugin;
}

const textOf = (node: Element): string =>
  node.children
    .map((child) => (child.type === "text" ? child.value : child.type === "element" ? textOf(child) : ""))
    .join("");

/** Claude quotes what it asks people: with one of them tagged, it is a card of
 *  its own. */
function markQuestion(quote: Element, names: string[], heading: string) {
  const text = textOf(quote);
  if (!/[?？]/.test(text) || findTags(text, names, true).length === 0) return;
  quote.properties = { ...quote.properties, className: [styles.question] };
  quote.children.unshift({
    type: "element",
    tagName: "div",
    properties: { className: [styles.questionHead] },
    children: [{ type: "text", value: heading }],
  });
}

function tagPlugin(people: readonly Person[], heading: string): TagPlugin {
  const names = namesOf(people);
  const walk = (node: Root | Element) => {
    for (let i = 0; i < node.children.length; i++) {
      const child = node.children[i];
      if (child.type === "element") {
        if (child.tagName === "blockquote") markQuestion(child, names, heading);
        if (!PLAIN.has(child.tagName)) walk(child);
      }
      if (child.type !== "text") continue;
      const tags = findTags(child.value, names, true);
      if (tags.length === 0) continue;
      const parts: ElementContent[] = [];
      let from = 0;
      for (const tag of tags) {
        const { name, color } = people[tag.who];
        parts.push(
          { type: "text", value: child.value.slice(from, tag.from) },
          {
            type: "element",
            tagName: "span",
            properties: { className: [styles.tag], style: `--person: ${personColor(color)}` },
            children: [{ type: "text", value: `@${name}` }],
          },
        );
        from = tag.to;
      }
      parts.push({ type: "text", value: child.value.slice(from) });
      node.children.splice(i, 1, ...parts);
      i += parts.length - 1;
    }
  };
  return () => walk;
}
