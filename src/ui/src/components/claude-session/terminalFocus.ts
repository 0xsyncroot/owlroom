/**
 * Whether a session that comes on screen may take the keyboard. Not from
 * someone who arrows along the tab strip, where the next arrow key has to
 * reach the next tab, and not from a field or dialog they are using.
 */
export function mayTakeFocus(doc: Document = document): boolean {
  const active = doc.activeElement;
  if (!active || active === doc.body) return true;
  if (active.closest('[role="dialog"], [role="menu"], [contenteditable="true"]')) return false;
  if (active.matches("input, select")) return false;
  if (active.matches("textarea")) return active.matches("[data-chat-input], .xterm-helper-textarea");
  const tab = active.closest('[role="tab"]');
  return !tab?.matches(":focus-visible");
}
