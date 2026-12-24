import type { HotkeyPlatform } from "../../../hotkeys/platform";

interface Point {
  x: number;
  y: number;
}
interface Size {
  width: number;
  height: number;
}
type Box = Pick<DOMRect, "left" | "top" | "width" | "height">;

/**
 * Whether a drag that the system reports is over `box`. The system knows
 * nothing of the page's own zoom, so the place is compared as a part of the
 * whole page. Windows counts in physical pixels, the others in logical ones,
 * though the event says physical for all of them.
 */
export function isOver(
  position: Point,
  view: Size,
  pixelRatio: number,
  platform: HotkeyPlatform,
  page: Box,
  box: Box,
): boolean {
  const ratio = platform === "windows" ? 1 : pixelRatio;
  const x = page.left + ((position.x * ratio) / view.width) * page.width;
  const y = page.top + ((position.y * ratio) / view.height) * page.height;
  return x >= box.left && x < box.left + box.width && y >= box.top && y < box.top + box.height;
}
