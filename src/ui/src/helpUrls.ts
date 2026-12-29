// The addresses the Help surfaces open (sidebar Help menu, Settings → Help,
// macOS Help submenu). `src-tauri/src/main.rs` repeats them as `const`s for
// the macOS submenu; change both together.

const REPO_URL = "https://github.com/0xsyncroot/owlroom";

/** Overview, install steps and links to the guides. */
export const HELP_DOCS_URL = `${REPO_URL}#readme`;

/** There are no GitHub releases yet, so a release page would be a 404. */
export const HELP_CHANGELOG_URL = `${REPO_URL}/blob/main/CHANGELOG.md`;

/** Which data goes where, and how to stop what need not be sent. */
export const HELP_PRIVACY_URL = `${REPO_URL}/blob/main/site/src/content/docs/privacy.mdx#which-data-goes-where`;

export const HELP_ISSUES_URL = `${REPO_URL}/issues/new`;
