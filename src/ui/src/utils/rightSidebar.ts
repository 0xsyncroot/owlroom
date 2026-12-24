export const RIGHT_SIDEBAR_WIDTH = 300;
/** Releases that kept the panel closed at first gave it this width. */
export const RIGHT_SIDEBAR_WIDTH_BEFORE = 250;

/** From this window width on the panel is open unless somebody closed it. */
export const RIGHT_SIDEBAR_ROOM = "(min-width: 1280px)";

export function hasRightSidebarRoom(): boolean {
  return typeof window !== "undefined" && window.matchMedia?.(RIGHT_SIDEBAR_ROOM).matches === true;
}
