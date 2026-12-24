import i18n, { isSupportedLanguage } from "../i18n";
import { getAppSetting } from "../services/tauri";

/** Longer than this nobody should look at an empty window. */
export const LANGUAGE_WAIT_MS = 1000;

async function takeSaved(): Promise<void> {
  const saved = await getAppSetting("language");
  if (saved && isSupportedLanguage(saved) && saved !== i18n.language) await i18n.changeLanguage(saved);
}

/** Take the language the person chose, before anything is drawn in another
 *  one. Never fails, and gives up waiting when the answer doesn't come. */
export async function applySavedLanguage(): Promise<void> {
  await Promise.race([
    takeSaved().catch((error) => console.error("Failed to load the saved language:", error)),
    new Promise((resolve) => setTimeout(resolve, LANGUAGE_WAIT_MS)),
  ]);
}
