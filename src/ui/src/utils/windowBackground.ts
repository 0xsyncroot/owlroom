import { setWindowBackground } from "../services/tauri/windowBackground";

/** Read by index.html, before there are any styles. */
const KEY = "owlroom.background";

/** A colour as styles are read, with three numbers, in hex. Null when it lets
 *  something shine through. */
export function hexOf(color: string): string | null {
  const parts = /^rgb\((\d+), (\d+), (\d+)\)$/.exec(color)?.slice(1);
  if (!parts) return null;
  return `#${parts.map((part) => Number(part).toString(16).padStart(2, "0")).join("")}`;
}

/** Keep the colour the app has now for the moment it is opened next time. */
export function keepBackground(): void {
  const root = document.documentElement;
  // What index.html put there covers the theme's own.
  root.style.removeProperty("background-color");
  const color = hexOf(getComputedStyle(root).backgroundColor);
  try {
    if (color) localStorage.setItem(KEY, color);
    else localStorage.removeItem(KEY);
  } catch {
    // Then it starts in the colour of the theme.
  }
  if (!color) return;
  setWindowBackground(color).catch((error: unknown) =>
    console.warn("Could not keep the window's colour:", error),
  );
}
