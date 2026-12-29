/** A dropdown whose list the page draws (see `select` in `theme.css`). The
 *  webviews that leave it to the system don't know `:open`. */
function hasOpenDropdown(): boolean {
  try {
    return document.querySelector("select:open") !== null;
  } catch {
    return false;
  }
}

/** Escape in an open list closes only the list, not the dialog around it too.
 *  Call it before anything else listens for keys. */
export function installDropdownEscape(): () => void {
  const onKeyDown = (event: KeyboardEvent) => {
    // The webview closes the list, unless somebody prevents that.
    if (event.key === "Escape" && hasOpenDropdown()) event.stopImmediatePropagation();
  };
  window.addEventListener("keydown", onKeyDown, true);
  return () => window.removeEventListener("keydown", onKeyDown, true);
}
