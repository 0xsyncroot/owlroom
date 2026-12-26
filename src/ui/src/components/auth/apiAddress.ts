/** An address a person types for an API key, as `claude_sign_in/address.rs`
 *  will read it: null when that is no address of the web. */
function parsed(text: string): URL | null {
  if (!startsLikeWeb(text)) return null;
  try {
    return new URL(text.trim());
  } catch {
    return null;
  }
}

const ANTHROPIC = "https://api.anthropic.com";

/** What two spellings of one address have in common. */
function common(text: string): string | null {
  const url = parsed(text.trim() || ANTHROPIC);
  if (!url) return null;
  return url.origin + url.pathname.replace(/\/+$/, "").replace(/\/v1(\/messages)?$/, "").replace(/\/+$/, "");
}

/** Whether the typed address is a good one, and another than the saved one. */
export function isOtherAddress(typed: string, saved: string | null): boolean {
  const next = common(typed);
  return next !== null && next !== common(saved ?? "");
}

/** Whether others on the network could read what is sent there. */
export function isUnencrypted(typed: string): boolean {
  const url = parsed(typed);
  if (url?.protocol !== "http:") return false;
  return !/^(localhost|.+\.localhost|127(\.\d+){3}|\[::1\])$/.test(url.hostname);
}

/** Whether the start of an address is right, so that something else is wrong
 *  with one that was turned down. */
export function startsLikeWeb(url: string): boolean {
  return /^\s*https?:\/\//i.test(url);
}
