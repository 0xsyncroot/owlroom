import { createContext, useContext, useEffect, useRef, useState } from "react";

/** What is this far below or above the visible part exists, too. */
const NEAR = "800px";

/** Marks what the parts scroll in. */
const NEARBY_ROOT = "data-nearby-root";

type Tell = (isNear: boolean, height: number) => void;

/** Tells the parts of one long page when they come near what is seen, and
 *  when they are far from it. */
export interface Nearby {
  watch: (part: Element, tell: Tell) => () => void;
}

export const NearbyContext = createContext<Nearby | null>(null);

/** Somebody selects text in it, or works in it with the keyboard. */
function isHeld(part: Element): boolean {
  if (part.contains(document.activeElement)) return true;
  const selection = document.getSelection();
  return (
    !!selection &&
    !selection.isCollapsed &&
    selection.rangeCount > 0 &&
    selection.getRangeAt(0).intersectsNode(part)
  );
}

/** One observer for all parts, however many there are. */
export function createNearby(): Nearby {
  const parts = new Map<Element, Tell>();
  const held = new Set<Element>();
  let observer: IntersectionObserver | null = null;

  const leave = (part: Element, height: number) => {
    // Without a height the whole page is hidden, and not only this part.
    if (height === 0) return;
    if (isHeld(part)) {
      held.add(part);
      return;
    }
    held.delete(part);
    parts.get(part)?.(false, height);
  };
  const onChange: IntersectionObserverCallback = (entries) => {
    const before = [...held];
    for (const { target, isIntersecting, boundingClientRect } of entries) {
      if (isIntersecting) {
        held.delete(target);
        parts.get(target)?.(true, boundingClientRect.height);
      } else {
        leave(target, boundingClientRect.height);
      }
    }
    // What was held may have been let go by now.
    for (const part of before) {
      if (held.has(part)) leave(part, part.getBoundingClientRect().height);
    }
  };

  return {
    watch(part, tell) {
      if (typeof IntersectionObserver === "undefined") return () => {};
      observer ??= new IntersectionObserver(onChange, {
        root: part.closest(`[${NEARBY_ROOT}]`),
        rootMargin: `${NEAR} 0px`,
      });
      parts.set(part, tell);
      observer.observe(part);
      return () => {
        parts.delete(part);
        held.delete(part);
        observer?.unobserve(part);
        if (parts.size > 0) return;
        observer?.disconnect();
        observer = null;
      };
    },
  };
}

/**
 * Whether a part is near what is seen: `null` until that is known. A part that
 * is far should be an empty element with the height it had, which is kept in
 * `heights` for `of`.
 */
export function useNearby<T extends HTMLElement>(heights: WeakMap<object, number>, of: object) {
  const nearby = useContext(NearbyContext);
  const ref = useRef<T>(null);
  const [near, setNear] = useState<boolean | null>(null);
  useEffect(() => {
    const part = ref.current;
    if (!part) return;
    return nearby?.watch(part, (isNear, height) => {
      if (!isNear) heights.set(of, height);
      setNear(isNear);
    });
  }, [nearby, heights, of]);
  return { ref, near, height: heights.get(of) };
}
