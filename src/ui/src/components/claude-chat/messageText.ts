/** Marks in the drawn conversation that the menu of a message goes by. */
const PROMPT = "[data-prompt]";
const SAID = "[data-said]";

/** What the mouse is on: a message a person sent, or what Claude said about
 *  it. */
export interface MessageAt {
  turnId: string;
  byPerson: boolean;
  /** What Claude said, as it reads. */
  said: string;
  selected: string;
}

/** What is selected, when some of it lies in this element. */
function selectedIn(element: Element): string {
  const selection = window.getSelection();
  if (!selection || selection.isCollapsed || !selection.containsNode(element, true)) return "";
  return selection.toString();
}

export function messageAt(target: EventTarget | null): MessageAt | null {
  if (!(target instanceof Element)) return null;
  const turn = target.closest<HTMLElement>("[data-turn]");
  if (!turn?.dataset.turn) return null;
  return {
    turnId: turn.dataset.turn,
    byPerson: target.closest(PROMPT) !== null,
    said: [...turn.querySelectorAll<HTMLElement>(SAID)]
      .map((part) => part.innerText.trim())
      .join("\n\n"),
    selected: selectedIn(turn),
  };
}

/** As a quote, with room for one's own words under it. */
export function asQuote(text: string): string {
  const lines = text.trim().split(/\r?\n/);
  return `${lines.map((line) => (line ? `> ${line}` : ">")).join("\n")}\n\n`;
}
