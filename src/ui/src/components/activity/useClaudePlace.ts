import { useEffect, useRef, useState, type RefObject } from "react";
import i18n from "../../i18n";
import type { SentMessage } from "../../stores/slices/claudeTeamSlice";
import { useAppStore } from "../../stores/useAppStore";
import type { ShownChat } from "../claude-chat/chatState";
import { loadOlderEntries } from "../claude-chat/followClaudeChat";
import { chooseView } from "../claude-chat/sessionView";
import type { Turn } from "../claude-chat/turns";
import { openSession } from "../sessions/sessionActions";
import { findMessage, findTagged, wordsOf } from "./findMessage";

/** Above the turn that was asked for, in px. */
const SPACE_ABOVE = 24;
const MARK_MS = 1600;
/** Before the next look when nothing came, as while the scrolling is getting
 *  the same entries. */
const LOOK_AGAIN_MS = 200;

const firstEntry = (sessionId: string) =>
  useAppStore.getState().claudeChats[sessionId]?.entries[0]?.id;

interface ClaudePlaceArgs {
  sessionId: string;
  chat: Pick<ShownChat, "status" | "hasMore">;
  turns: readonly Turn[];
  scrollerRef: RefObject<HTMLElement | null>;
  /** Holds the turns that are drawn. The one that is asked for always is. */
  columnRef: RefObject<HTMLElement | null>;
  /** Keep an element where it is, and stop following the end. */
  hold: (element: Element) => void;
  /** Go to the end, and follow it. */
  toEnd: () => void;
}

function gone(): void {
  const store = useAppStore.getState();
  store.askForClaudePlace(null);
  store.addToast(i18n.t("panel:place_gone"));
}

function mark(element: Element): void {
  // Tests have no animations.
  element.animate?.(
    [{ backgroundColor: "var(--hover-bg)" }, { backgroundColor: "transparent" }],
    { duration: MARK_MS, easing: "ease-in" },
  );
}

/** The line with the tag, in a turn that may be longer than the window. */
function lineWith(turn: Element, tag: string): Element {
  const words = wordsOf(tag);
  const lines = turn.querySelectorAll("p, li, h1, h2, h3, h4, blockquote, td");
  return Array.from(lines).findLast((line) => wordsOf(line.textContent ?? "").startsWith(words)) ?? turn;
}

/** Go to the place in the conversation that `askForClaudePlace` named, getting
 *  older entries until it is there. */
export function useClaudePlace({
  sessionId,
  chat,
  turns,
  scrollerRef,
  columnRef,
  hold,
  toEnd,
}: ClaudePlaceArgs): void {
  const asked = useAppStore((s) =>
    s.claudePlaceAsked?.sessionId === sessionId ? s.claudePlaceAsked : null,
  );
  const loading = useRef(false);
  /** One more look after older entries came. */
  const [looks, setLooks] = useState(0);
  /** The entry it was found in, with the tag it was found by. */
  const tagged = useRef<{ entryId: string; tag: string } | null>(null);
  const { status, hasMore } = chat;

  useEffect(() => {
    if (!asked || loading.current || status === "loading") return;
    const { askForClaudePlace } = useAppStore.getState();
    const { message, tag } = asked;
    if (tag !== undefined) {
      const found = findTagged(turns.flatMap((turn) => turn.entries), tag);
      tagged.current = found && { entryId: found.id, tag };
      askForClaudePlace(found && { sessionId, entryId: found.id });
      if (!found) toEnd();
      return;
    }
    if (message) {
      const more = hasMore && status === "ready";
      const found = findMessage(turns.flatMap((turn) => turn.entries), message, more);
      if (found !== "older") {
        // Its turn is drawn first. One that isn't there leaves the chat as
        // it is: the session is open, and that is what was clicked on.
        askForClaudePlace(found && { sessionId, entryId: found.id });
        return;
      }
    }
    const entryId = asked.entryId;
    const turn = turns.find(({ entries }) => entries.some((entry) => entry.id === entryId));
    const drawn =
      turn && columnRef.current?.querySelector(`[data-turn="${CSS.escape(turn.id)}"]`);
    if (drawn && scrollerRef.current) {
      const by = tagged.current;
      const element = by && by.entryId === entryId ? lineWith(drawn, by.tag) : drawn;
      tagged.current = null;
      const scroller = scrollerRef.current;
      const move = element.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
      hold(element);
      scroller.scrollTop += move - SPACE_ABOVE;
      hold(element);
      mark(element);
      askForClaudePlace(null);
      return;
    }
    if (!hasMore || status !== "ready") return gone();
    loading.current = true;
    const before = firstEntry(sessionId);
    loadOlderEntries(sessionId)
      .catch((error) => {
        console.error("Failed to load older entries:", error);
        if (message) askForClaudePlace(null);
        else gone();
      })
      .finally(() => {
        const look = () => {
          loading.current = false;
          setLooks((n) => n + 1);
        };
        if (firstEntry(sessionId) !== before) look();
        else setTimeout(look, LOOK_AGAIN_MS);
      });
  }, [asked, looks, status, hasMore, turns, sessionId, scrollerRef, columnRef, hold, toEnd]);
}

/** Open a session's chat at one of its entries, at a message that was sent
 *  there, or at what somebody was tagged with. */
export function showClaudePlace(
  workspaceId: string,
  sessionId: string,
  place: string | SentMessage | { tag: string },
): void {
  const store = useAppStore.getState();
  openSession(workspaceId, sessionId);
  if (store.claudeChats[sessionId]?.status !== "missing") {
    store.updateClaudeView(sessionId, (view) => chooseView(view, "chat"));
  }
  store.askForClaudePlace(
    typeof place === "string"
      ? { sessionId, entryId: place }
      : "tag" in place
        ? { sessionId, tag: place.tag }
        : { sessionId, message: place },
  );
}
