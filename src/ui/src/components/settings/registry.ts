// Settings registry: the one list of Settings pages (with their search aliases
// and the older section ids that lead to them) and of the searchable settings
// inside them.
//
// Pure data and helpers, no React, so the nav, the search box and the
// "Modified only" filter all read the same source and tests can pin it.
//
// Defaults live here as the exact strings the section code treats as "unset"
// (the value a fresh install behaves as). Each default is pinned against the
// section's own constant in `registry.test.ts`.
// Pinned against `utils/fontSettings` by registry.test.ts. Not imported here so
// the registry stays free of the i18n and store modules that file pulls in.
const UI_FONT_SIZE_DEFAULT = 13;
const TERMINAL_FONT_SIZE_DEFAULT = 13;
// Mirrors `DEFAULT_CDN_ALLOWLIST` in `src/documents/settings.rs`, serialized the
// way the core stores it, so an untouched or restored list is not "modified".
const DEFAULT_DOCUMENTS_CDN_ALLOWLIST =
  '["cdn.jsdelivr.net","cdnjs.cloudflare.com","unpkg.com"]';

import { DEFAULT_VIEW, type ClaudeView } from "../claude-chat/sessionView";

export interface SettingsSectionDef {
  /** Persisted in `settingsSection`; never renamed. */
  id: string;
  /** Current sentence-case label key (`settings` namespace). */
  labelKey: string;
  /** Labels this page (or fold) carried before; searchable aliases. */
  legacyLabelKeys?: readonly string[];
  /** Extra search aliases (literal English words, matched case-insensitively). */
  keywords: readonly string[];
}

/** The ten Settings pages, in nav order. */
export const SETTINGS_SECTIONS: readonly SettingsSectionDef[] = [
  {
    id: "general",
    labelKey: "nav_general",
    legacyLabelKeys: ["nav_general_updates"],
    keywords: ["tray", "language", "version", "worktree directory"],
  },
  { id: "claude", labelKey: "nav_claude", keywords: ["sign in", "login", "claude auth", "accounts", "claude code", "subscription", "api key", "base url", "gateway"] },
  {
    id: "claude-code-plugins",
    labelKey: "nav_claude_code_plugins_sentence",
    legacyLabelKeys: ["nav_claude_code_plugins"],
    keywords: ["marketplace", "skills", "claude code plugins"],
  },
  {
    id: "models",
    labelKey: "nav_agents_providers",
    legacyLabelKeys: ["nav_models_providers", "nav_models"],
    keywords: [
      "providers",
      "codex",
      "antigravity",
      "backends",
      "api key",
      "ollama",
      "endpoint",
      "workspace naming",
      "naming model",
      "auto rename",
      "branch name",
    ],
  },
  {
    id: "other-agents",
    labelKey: "nav_other_agents",
    keywords: ["codex", "antigravity", "acp", "plan mode", "fast mode", "thinking", "effort", "tool calls", "attachments"],
  },
  {
    id: "pinned-prompts",
    labelKey: "nav_pinned_prompts_sentence",
    legacyLabelKeys: ["nav_pinned_prompts"],
    keywords: ["prompts", "pills", "quick prompts", "snippets"],
  },
  {
    id: "git",
    labelKey: "nav_git_worktrees",
    legacyLabelKeys: ["nav_git_branches", "nav_git"],
    keywords: ["branch", "prefix", "ci", "auto-fix", "archive", "pull request", "scm"],
  },
  {
    id: "appearance",
    labelKey: "nav_appearance_editor",
    legacyLabelKeys: ["nav_appearance"],
    keywords: ["theme", "font", "dark", "light", "color", "size"],
  },
  { id: "keyboard-notifications", labelKey: "nav_keyboard_notifications", keywords: [] },
  { id: "advanced", labelKey: "nav_advanced", keywords: [] },
];

export interface AdvancedPartDef extends SettingsSectionDef {
  /** One sentence shown on the closed fold. */
  descKey: string;
}

/**
 * The folds of the Advanced page, in display order. Their ids are valid section
 * ids: opening one opens Advanced with that fold unfolded.
 */
export const ADVANCED_PARTS: readonly AdvancedPartDef[] = [
  {
    id: "environment",
    labelKey: "nav_environment",
    descKey: "advanced_environment_desc",
    keywords: ["env", "direnv", "mise", "dotenv", "nix", "shell", "variables"],
  },
  {
    id: "plugins",
    labelKey: "nav_plugins_voice",
    legacyLabelKeys: ["nav_plugins"],
    descKey: "advanced_plugins_desc",
    keywords: ["lua", "scm", "env provider", "extensions", "voice", "dictation"],
  },
  {
    id: "community",
    labelKey: "nav_community_plugins",
    legacyLabelKeys: ["nav_community"],
    descKey: "advanced_community_desc",
    keywords: ["registry", "share", "install plugins", "themes"],
  },
  {
    id: "factories",
    labelKey: "nav_factories",
    descKey: "advanced_factories_desc",
    keywords: ["factory", "recipe", "templates", "roles", "lead", "workers", "reviewers"],
  },
  {
    id: "documents-cdn",
    labelKey: "nav_document_cdns",
    descKey: "advanced_cdn_desc",
    keywords: ["cdn", "documents"],
  },
  { id: "tray-icon", labelKey: "nav_tray_icon", descKey: "advanced_tray_icon_desc", keywords: ["menu bar"] },
  {
    id: "owlroom-terminal-tab",
    labelKey: "nav_owlroom_terminal",
    descKey: "advanced_owlroom_terminal_desc",
    keywords: ["owlroom terminal"],
  },
  {
    id: "diagnostics",
    labelKey: "nav_diagnostics",
    descKey: "advanced_diagnostics_desc",
    keywords: ["logs", "debug", "report", "health"],
  },
];

export interface FormerSectionDef {
  /** Section id from before the pages were merged; still accepted everywhere. */
  id: string;
  /** Page that holds its settings now. */
  page: string;
  /** `data-setting-id` to scroll to on that page. */
  anchor?: string;
  /** Every label it carried; searchable. Empty when its settings are gone. */
  labelKeys: readonly string[];
  keywords: readonly string[];
}

/**
 * Section ids that no longer have a page of their own. Persisted state, deep
 * links (`openSettings("notifications")`) and `/config <section>` still use them.
 */
export const FORMER_SECTIONS: readonly FormerSectionDef[] = [
  {
    id: "apps",
    page: "general",
    anchor: "section-apps",
    labelKeys: ["nav_apps"],
    keywords: ["open in", "editor apps", "workspace apps"],
  },
  {
    id: "cli",
    page: "general",
    anchor: "section-cli",
    labelKeys: ["nav_command_line", "nav_cli"],
    keywords: ["owlroom cli", "path", "install", "terminal command"],
  },
  {
    id: "help",
    page: "general",
    anchor: "section-help",
    labelKeys: ["nav_help"],
    keywords: ["shortcuts", "changelog", "docs", "about", "support"],
  },
  {
    id: "claude-flags",
    page: "claude",
    anchor: "section-claude-flags",
    labelKeys: ["nav_claude_cli_flags", "nav_claude_flags"],
    keywords: ["claude cli", "flags", "arguments", "permissions", "settings json"],
  },
  {
    id: "new-chat-defaults",
    page: "models",
    anchor: "default-model",
    labelKeys: ["nav_new_chat_defaults"],
    keywords: ["default model"],
  },
  {
    id: "documents",
    page: "other-agents",
    anchor: "documents-enabled",
    labelKeys: ["nav_documents"],
    keywords: ["html", "reports", "publish"],
  },
  {
    id: "experimental",
    page: "other-agents",
    anchor: "owlroom-mcp",
    labelKeys: ["nav_experimental"],
    keywords: ["mcp", "labs", "beta", "owlroom mcp"],
  },
  {
    id: "storage",
    page: "git",
    anchor: "section-storage",
    labelKeys: ["nav_storage_worktrees", "nav_storage"],
    keywords: ["worktree", "disk", "cleanup", "orphan"],
  },
  {
    id: "editor",
    page: "appearance",
    anchor: "section-editor",
    labelKeys: ["nav_editor"],
    keywords: ["gutter", "minimap", "word wrap", "monaco"],
  },
  {
    id: "keyboard",
    page: "keyboard-notifications",
    anchor: "section-keyboard",
    labelKeys: ["nav_keyboard"],
    keywords: ["shortcuts", "hotkeys", "keybindings"],
  },
  {
    id: "notifications",
    page: "keyboard-notifications",
    anchor: "section-notifications",
    labelKeys: ["nav_notifications_sounds", "nav_notifications"],
    keywords: ["sound", "volume", "mute", "alerts", "openpeon", "pack", "command"],
  },
  // Removed: the Scheduled view shows and edits the same tasks.
  { id: "automation", page: "general", labelKeys: [], keywords: [] },
];

export interface ResolvedSection {
  /** A page id, or the untouched `repo:<id>`. */
  page: string;
  /** Fold of the Advanced page to unfold. */
  part: string | null;
  /** `data-setting-id` to scroll to; null opens the page at the top. */
  anchor: string | null;
}

/** `data-setting-id` of a fold on the Advanced page. */
export function partAnchor(partId: string): string {
  return `part-${partId}`;
}

/** Where a section id, current or former, opens. Unknown ids open General. */
export function resolveSection(sectionId: string | null | undefined): ResolvedSection {
  if (sectionId?.startsWith(REPO_SECTION_PREFIX)) return { page: sectionId, part: null, anchor: null };
  if (SETTINGS_SECTIONS.some((s) => s.id === sectionId)) {
    return { page: sectionId as string, part: null, anchor: null };
  }
  const part = ADVANCED_PARTS.find((p) => p.id === sectionId);
  if (part) return { page: "advanced", part: part.id, anchor: partAnchor(part.id) };
  const former = FORMER_SECTIONS.find((s) => s.id === sectionId);
  return { page: former?.page ?? "general", part: null, anchor: former?.anchor ?? null };
}

/** Prefix of per-repository section ids (`repo:<id>`). */
export const REPO_SECTION_PREFIX = "repo:";

/** Sections whose settings have per-repository storage (decision D1). */
export const REPO_SCOPED_SECTIONS: readonly string[] = ["pinned-prompts"];

export function sectionHasRepoScope(sectionId: string): boolean {
  return sectionId.startsWith(REPO_SECTION_PREFIX) || REPO_SCOPED_SECTIONS.includes(sectionId);
}

// ---- Searchable settings -------------------------------------------------

export type SettingKind = "bool" | "enum" | "number" | "text";

export interface SettingDef {
  /** Stable id; also the `data-setting-id` of the row. */
  id: string;
  /** Page that shows the row. */
  section: string;
  /** Fold of the Advanced page that holds the row. */
  part?: string;
  /** Section the row stood in before the pages were merged; searchable. */
  was?: string;
  labelKey: string;
  /** Optional description key (omit when the text needs interpolation). */
  descKey?: string;
  keywords?: readonly string[];
  kind: SettingKind;
  /**
   * App-setting keys that hold this setting and the stored value each one has
   * when untouched. A missing key means "default". More than one key means the
   * setting is modified if any of them differs.
   */
  keys: readonly { key: string; default: string }[];
  /** Enum values -> label keys, used to render the current value. */
  optionLabelKeys?: Readonly<Record<string, string>>;
  /** Unit appended to a number value ("px", "s"). */
  unit?: string;
  /**
   * False when the value has no fixed default (it is derived, or "unset" means
   * "pick for me"). The setting is searchable and shows its value but is never
   * counted as modified.
   */
  tracked?: boolean;
  /**
   * The row only renders while another setting is on (or lives inside its
   * row). Opening a hit highlights that setting's row instead.
   */
  revealedBy?: string;
  /**
   * False when putting the default back needs more than writing the keys
   * (confirmation dialogs, cleanup). The row still shows "Modified".
   */
  resettable?: boolean;
  /** Store/DOM syncing after the stored keys were reset. */
  afterReset?: (fx: ResetEffects) => void | Promise<unknown>;
}

/** Side effects a reset needs beyond writing the app-setting keys. */
export interface ResetEffects {
  setDefaultAgentBackendId(id: string): void;
  /** Keep default effort and fast mode valid after the default model changed. */
  normalizeDefaultsForModel(model: string, backendId: string): Promise<void>;
  setOwlroomTerminalEnabled(enabled: boolean): void;
  setClaudeDefaultView(view: ClaudeView): void;
  setUiFontSize(size: number): void;
  setTerminalFontSize(size: number): void;
  setToolDisplayMode(mode: "grouped" | "inline"): void;
  setExtendedToolCallOutput(enabled: boolean): void;
  setRichBlocksEnabled(enabled: boolean): void;
  setFactorySubagentNotifications(enabled: boolean): void;
  setShowSidebarRunningCommands(enabled: boolean): void;
  setEditorGitGutterBase(base: "head" | "merge_base"): void;
  setEditorMinimapEnabled(enabled: boolean): void;
  setRevealActiveFileInTree(enabled: boolean): void;
  setOwlroomMcpEnabled(enabled: boolean): void;
  setProjectViewIssuesPrsEnabled(enabled: boolean): void;
  changeLanguage(lang: string): Promise<unknown> | void;
}

const bool = (key: string, defaultValue: "true" | "false") => [{ key, default: defaultValue }] as const;

export const SETTINGS: readonly SettingDef[] = [
  // General
  {
    id: "language",
    section: "general",
    labelKey: "general_language",
    descKey: "general_language_desc",
    keywords: ["locale", "translation"],
    kind: "enum",
    keys: [{ key: "language", default: "en" }],
    afterReset: (fx) => fx.changeLanguage("en"),
  },
  {
    id: "worktree-base-dir",
    section: "general",
    labelKey: "general_worktree_dir",
    descKey: "general_worktree_desc",
    keywords: ["workspaces folder", "path", "worktree base directory"],
    kind: "text",
    keys: [{ key: "worktree_base_dir", default: "" }],
    tracked: false,
  },
  {
    id: "system-tray",
    section: "general",
    labelKey: "general_system_tray",
    descKey: "general_system_tray_desc",
    keywords: ["menu bar", "minimize", "owlroom"],
    kind: "bool",
    keys: bool("tray_enabled", "true"),
  },
  {
    id: "default-terminal",
    section: "general",
    was: "apps",
    labelKey: "workspace_apps_default_terminal",
    descKey: "workspace_apps_default_terminal_desc",
    keywords: ["open in terminal", "iterm", "ghostty", "wezterm"],
    kind: "text",
    keys: [{ key: "default_terminal_app_id", default: "" }],
    // "Auto" deletes the key instead of writing a value.
    tracked: false,
  },
  // Claude
  {
    id: "claude-session-view",
    section: "claude",
    was: "general",
    labelKey: "claude_session_view",
    descKey: "claude_session_view_desc",
    keywords: ["chat", "terminal", "claude code", "sessions"],
    kind: "enum",
    keys: [{ key: "claude_session_view", default: DEFAULT_VIEW }],
    optionLabelKeys: { chat: "claude_session_view_chat", terminal: "claude_session_view_terminal" },
    afterReset: (fx) => fx.setClaudeDefaultView(DEFAULT_VIEW),
  },
  {
    id: "claude-open-mode",
    section: "claude",
    was: "claude-flags",
    labelKey: "claude_open_mode",
    descKey: "claude_open_mode_desc",
    keywords: ["bypass", "permissions", "dangerously skip permissions", "approve", "ask"],
    kind: "enum",
    keys: [{ key: "claude_open_mode", default: "bypass" }],
    optionLabelKeys: { bypass: "claude_open_mode_bypass", cli: "claude_open_mode_cli" },
  },
  {
    id: "claude-rest",
    section: "claude",
    labelKey: "claude_rest",
    descKey: "claude_rest_desc",
    keywords: ["idle", "memory", "ram", "sleep", "rest", "processes", "mcp"],
    kind: "enum",
    keys: [{ key: "claude_rest_after_minutes", default: "15" }],
    optionLabelKeys: { "0": "claude_rest_never" },
  },
  {
    id: "claude-usage-data",
    section: "claude",
    labelKey: "claude_usage_data",
    descKey: "claude_usage_data_desc",
    keywords: ["telemetry", "privacy", "tracking", "analytics", "error reports", "metrics", "anthropic"],
    kind: "bool",
    keys: bool("claude_usage_data_enabled", "true"),
  },
  // Agents and providers
  {
    id: "default-model",
    section: "models",
    was: "new-chat-defaults",
    labelKey: "models_default_model",
    descKey: "models_default_model_desc",
    keywords: ["model", "opus", "sonnet", "agent", "harness", "backend"],
    kind: "text",
    keys: [
      { key: "default_model", default: "opus" },
      { key: "default_agent_backend", default: "anthropic" },
    ],
    afterReset: async (fx) => {
      fx.setDefaultAgentBackendId("anthropic");
      // Same effort / fast mode normalisation the picker applies.
      await fx.normalizeDefaultsForModel("opus", "anthropic");
    },
  },
  {
    id: "alternative-backends",
    section: "models",
    labelKey: "models_alternative_backends",
    descKey: "models_alternative_backends_desc",
    keywords: ["providers", "ollama", "openai", "gateway"],
    kind: "bool",
    keys: bool("alternative_backends_enabled", "false"),
    resettable: false,
  },
  {
    id: "codex",
    section: "models",
    labelKey: "models_codex",
    descKey: "models_codex_desc",
    keywords: ["openai", "gpt"],
    kind: "bool",
    keys: bool("codex_enabled", "false"),
    // The first launch turns it on when the CLI is found, so there is no fixed
    // default to compare with.
    tracked: false,
    resettable: false,
  },
  {
    id: "antigravity",
    section: "models",
    labelKey: "models_antigravity",
    descKey: "models_antigravity_desc",
    keywords: ["agy", "google", "gemini", "providers"],
    kind: "bool",
    keys: bool("antigravity_enabled", "false"),
    // The first launch turns it on when the CLI is found, so there is no fixed
    // default to compare with.
    tracked: false,
    resettable: false,
  },
  // Other agents
  {
    id: "default-effort",
    section: "other-agents",
    was: "new-chat-defaults",
    labelKey: "models_default_effort",
    descKey: "models_default_effort_desc",
    keywords: ["reasoning", "intelligence", "thinking budget"],
    kind: "enum",
    keys: [{ key: "default_effort", default: "auto" }],
  },
  {
    id: "default-show-thinking",
    section: "other-agents",
    was: "new-chat-defaults",
    labelKey: "models_show_thinking",
    descKey: "models_show_thinking_desc",
    keywords: ["reasoning", "codex"],
    kind: "bool",
    keys: bool("default_show_thinking", "false"),
  },
  {
    id: "default-plan-mode",
    section: "other-agents",
    was: "new-chat-defaults",
    labelKey: "models_default_plan_mode",
    descKey: "models_default_plan_mode_desc",
    kind: "bool",
    keys: bool("default_plan_mode", "false"),
  },
  {
    id: "default-fast-mode",
    section: "other-agents",
    was: "new-chat-defaults",
    labelKey: "models_default_fast_mode",
    descKey: "models_default_fast_mode_desc",
    kind: "bool",
    keys: bool("default_fast_mode", "false"),
  },
  {
    id: "group-tool-calls",
    section: "other-agents",
    was: "appearance",
    labelKey: "appearance_group_tool_calls",
    descKey: "appearance_group_tool_calls_desc",
    keywords: ["collapse", "inline"],
    kind: "enum",
    keys: [{ key: "tool_display_mode", default: "grouped" }],
    optionLabelKeys: { grouped: "value_on", inline: "value_off" },
    afterReset: (fx) => fx.setToolDisplayMode("grouped"),
  },
  {
    id: "extended-tool-output",
    section: "other-agents",
    was: "appearance",
    labelKey: "appearance_extended_tool_call_output",
    descKey: "appearance_extended_tool_call_output_desc",
    keywords: ["extended tool call output", "expandable", "rows"],
    kind: "bool",
    keys: bool("extended_tool_call_output", "false"),
    afterReset: (fx) => fx.setExtendedToolCallOutput(false),
  },
  {
    id: "rich-blocks",
    section: "other-agents",
    was: "appearance",
    labelKey: "appearance_rich_blocks",
    descKey: "appearance_rich_blocks_desc",
    keywords: ["metrics", "chart", "table", "status", "data"],
    kind: "bool",
    keys: bool("rich_blocks_enabled", "true"),
    afterReset: (fx) => fx.setRichBlocksEnabled(true),
  },
  {
    id: "owlroom-mcp",
    section: "other-agents",
    was: "experimental",
    labelKey: "experimental_owlroom_mcp",
    descKey: "experimental_owlroom_mcp_desc",
    keywords: ["owlroom mcp"],
    kind: "bool",
    keys: bool("owlroom_mcp_enabled", "false"),
    afterReset: (fx) => fx.setOwlroomMcpEnabled(false),
  },
  {
    id: "agent-attachments",
    section: "other-agents",
    was: "plugins",
    labelKey: "agent_attachments",
    descKey: "agent_attachments_desc",
    keywords: ["send file to user", "images", "screenshots", "pdf", "plugins"],
    kind: "bool",
    keys: bool("builtin_plugin:send_to_user:enabled", "true"),
    tracked: false,
  },
  {
    id: "documents-enabled",
    section: "other-agents",
    was: "documents",
    labelKey: "documents_enabled",
    descKey: "documents_enabled_desc",
    keywords: ["publish", "html", "reports"],
    kind: "bool",
    keys: bool("documents_enabled", "true"),
  },
  {
    id: "checkpoint-retention",
    section: "other-agents",
    was: "storage",
    labelKey: "checkpoint_retention_title",
    keywords: ["snapshots", "restore", "checkpoint file retention"],
    kind: "number",
    keys: [{ key: "checkpoint_retention_count", default: "50" }],
  },
  // Git and worktrees
  {
    id: "branch-prefix",
    section: "git",
    labelKey: "git_branch_prefix",
    descKey: "git_branch_prefix_desc",
    keywords: ["branch name", "username", "feature/"],
    kind: "enum",
    keys: [{ key: "git_branch_prefix_mode", default: "username" }],
    optionLabelKeys: {
      username: "git_prefix_username_no_git",
      custom: "git_prefix_custom",
      none: "git_prefix_none",
    },
  },
  {
    id: "git-delete-branch",
    section: "git",
    labelKey: "git_delete_branch",
    descKey: "git_delete_branch_desc",
    kind: "bool",
    keys: bool("git_delete_branch_on_archive", "false"),
  },
  {
    id: "archive-on-merge",
    section: "git",
    was: "general",
    labelKey: "general_archive_on_merge",
    descKey: "general_archive_on_merge_desc",
    keywords: ["pull request", "merged"],
    kind: "bool",
    keys: bool("archive_on_merge", "false"),
  },
  {
    id: "ci-auto-fix",
    section: "git",
    labelKey: "git_ci_auto_fix",
    descKey: "git_ci_auto_fix_desc",
    keywords: ["ci", "checks", "failing"],
    kind: "bool",
    keys: bool("ci_auto_fix_enabled", "false"),
  },
  {
    id: "ci-model",
    section: "git",
    labelKey: "git_ci_model",
    descKey: "git_ci_model_hint",
    keywords: ["auto-fix model", "ci"],
    kind: "text",
    keys: [
      { key: "ci_auto_fix_model", default: "" },
      { key: "ci_auto_fix_model_provider", default: "" },
    ],
    revealedBy: "ci-auto-fix",
  },
  {
    id: "ci-prompt",
    section: "git",
    labelKey: "git_ci_prompt_template",
    keywords: ["auto-fix prompt", "ci", "template"],
    kind: "text",
    keys: [{ key: "ci_auto_fix_prompt", default: "" }],
    revealedBy: "ci-auto-fix",
  },
  {
    id: "ci-cooldown",
    section: "git",
    labelKey: "git_ci_cooldown",
    descKey: "git_ci_cooldown_hint",
    keywords: ["minimum time"],
    kind: "number",
    unit: "s",
    keys: [{ key: "ci_auto_fix_cooldown_seconds", default: "300" }],
    revealedBy: "ci-auto-fix",
  },
  {
    id: "project-view-issues-prs",
    section: "git",
    labelKey: "git_project_view_issues_prs",
    descKey: "git_project_view_issues_prs_desc",
    keywords: ["issues", "pull requests", "overview"],
    kind: "bool",
    keys: bool("project_view_issues_prs_enabled", "false"),
    afterReset: (fx) => fx.setProjectViewIssuesPrsEnabled(false),
  },
  // Appearance and editor
  {
    id: "color-theme",
    section: "appearance",
    labelKey: "appearance_follow_system",
    descKey: "appearance_follow_system_desc",
    keywords: ["theme", "dark mode", "light mode", "color theme"],
    kind: "enum",
    keys: [{ key: "theme_mode", default: "dark" }],
    resettable: false,
  },
  {
    id: "dark-theme",
    section: "appearance",
    labelKey: "appearance_dark_theme",
    descKey: "appearance_color_theme_desc",
    keywords: ["theme", "colors"],
    kind: "text",
    keys: [{ key: "theme_dark", default: "default-dark" }],
    resettable: false,
  },
  {
    id: "light-theme",
    section: "appearance",
    labelKey: "appearance_light_theme",
    descKey: "appearance_color_theme_desc",
    keywords: ["theme", "colors"],
    kind: "text",
    keys: [{ key: "theme_light", default: "default-light" }],
    resettable: false,
  },
  {
    id: "ui-font-size",
    section: "appearance",
    labelKey: "appearance_ui_font_size",
    keywords: ["zoom", "text size"],
    kind: "number",
    unit: "px",
    keys: [{ key: "ui_font_size", default: String(UI_FONT_SIZE_DEFAULT) }],
    afterReset: (fx) => fx.setUiFontSize(UI_FONT_SIZE_DEFAULT),
  },
  {
    id: "terminal-font-size",
    section: "appearance",
    labelKey: "appearance_terminal_font_size",
    descKey: "appearance_terminal_font_size_desc",
    kind: "number",
    unit: "px",
    keys: [{ key: "terminal_font_size", default: String(TERMINAL_FONT_SIZE_DEFAULT) }],
    afterReset: (fx) => fx.setTerminalFontSize(TERMINAL_FONT_SIZE_DEFAULT),
  },
  {
    id: "interface-font",
    section: "appearance",
    labelKey: "appearance_interface_font",
    descKey: "appearance_interface_font_desc",
    keywords: ["font", "typeface", "sans"],
    kind: "text",
    keys: [{ key: "font_family_sans", default: "" }],
    resettable: false,
  },
  {
    id: "monospace-font",
    section: "appearance",
    labelKey: "appearance_monospace_font",
    descKey: "appearance_monospace_font_desc",
    keywords: ["font", "typeface", "code", "terminal"],
    kind: "text",
    keys: [{ key: "font_family_mono", default: "" }],
    resettable: false,
  },
  {
    id: "sidebar-running-commands",
    section: "appearance",
    labelKey: "appearance_show_running_commands",
    descKey: "appearance_show_running_commands_desc",
    keywords: ["processes", "sidebar", "foreground"],
    kind: "bool",
    keys: bool("show_sidebar_running_commands", "false"),
    afterReset: (fx) => fx.setShowSidebarRunningCommands(false),
  },
  {
    id: "editor-gutter-base",
    section: "appearance",
    was: "editor",
    labelKey: "editor_gutter_base_label",
    descKey: "editor_gutter_base_desc",
    keywords: ["git gutter", "diff markers"],
    kind: "enum",
    keys: [{ key: "editor_git_gutter_base", default: "head" }],
    optionLabelKeys: { head: "editor_gutter_base_head", merge_base: "editor_gutter_base_merge_base" },
    afterReset: (fx) => fx.setEditorGitGutterBase("head"),
  },
  {
    id: "editor-minimap",
    section: "appearance",
    was: "editor",
    labelKey: "editor_minimap_label",
    descKey: "editor_minimap_desc",
    keywords: ["scaled-down overview", "monaco"],
    kind: "bool",
    keys: bool("editor_minimap_enabled", "false"),
    afterReset: (fx) => fx.setEditorMinimapEnabled(false),
  },
  {
    id: "editor-reveal-active-file",
    section: "appearance",
    was: "editor",
    labelKey: "editor_reveal_active_file_label",
    descKey: "editor_reveal_active_file_desc",
    keywords: ["file tree", "follow", "reveal active file"],
    kind: "bool",
    keys: bool("editor_reveal_active_file_in_tree", "true"),
    afterReset: (fx) => fx.setRevealActiveFileInTree(true),
  },
  // Keyboard and notifications
  {
    id: "sound-source",
    section: "keyboard-notifications",
    was: "notifications",
    labelKey: "notifications_sound_source",
    descKey: "notifications_sound_source_desc",
    kind: "enum",
    keys: [{ key: "sound_source", default: "system" }],
    optionLabelKeys: { system: "notifications_system_sounds", openpeon: "notifications_openpeon" },
  },
  {
    id: "sound-volume",
    section: "keyboard-notifications",
    was: "notifications",
    labelKey: "notifications_volume",
    descKey: "notifications_volume_desc",
    keywords: ["master volume", "playback"],
    kind: "number",
    keys: [{ key: "cesp_volume", default: "1.00" }],
  },
  {
    id: "sound-mute",
    section: "keyboard-notifications",
    was: "notifications",
    labelKey: "notifications_mute",
    descKey: "notifications_mute_desc",
    kind: "bool",
    keys: bool("cesp_muted", "false"),
  },
  {
    id: "notification-command",
    section: "keyboard-notifications",
    was: "notifications",
    labelKey: "notifications_command",
    descKey: "notifications_command_desc",
    keywords: ["shell", "script"],
    kind: "text",
    keys: [{ key: "notification_command", default: "" }],
  },
  // Advanced
  {
    id: "factory-subagent-notifications",
    section: "advanced",
    part: "factories",
    was: "notifications",
    labelKey: "notifications_factory_subagent",
    descKey: "notifications_factory_subagent_desc",
    keywords: ["factory", "subagent", "worker", "reviewer", "sound", "quiet", "mute"],
    kind: "bool",
    keys: bool("factory_subagent_notifications", "false"),
    afterReset: (fx) => fx.setFactorySubagentNotifications(false),
  },
  {
    id: "documents-cdn-allowlist",
    section: "advanced",
    part: "documents-cdn",
    was: "documents",
    labelKey: "documents_cdn",
    descKey: "documents_cdn_desc",
    keywords: ["cdn", "scripts", "fonts", "hosts", "allowlist", "jsdelivr", "unpkg", "cdnjs"],
    kind: "text",
    // The three defaults, as the compact JSON the core stores (pinned in
    // registry.test.ts).
    keys: [{ key: "documents_cdn_allowlist", default: DEFAULT_DOCUMENTS_CDN_ALLOWLIST }],
  },
  {
    id: "tray-icon-style",
    section: "advanced",
    part: "tray-icon",
    was: "general",
    labelKey: "general_tray_icon_style",
    descKey: "general_tray_icon_style_desc",
    kind: "enum",
    keys: [{ key: "tray_icon_style", default: "auto" }],
    optionLabelKeys: {
      auto: "general_tray_auto",
      light: "general_tray_light",
      dark: "general_tray_dark",
      color: "general_tray_color",
    },
  },
  {
    id: "owlroom-terminal",
    section: "advanced",
    part: "owlroom-terminal-tab",
    was: "general",
    labelKey: "general_owlroom_terminal",
    descKey: "general_owlroom_terminal_desc",
    keywords: ["provisioning", "background tasks", "owlroom terminal"],
    kind: "bool",
    keys: bool("owlroom_terminal_enabled", "true"),
    afterReset: (fx) => fx.setOwlroomTerminalEnabled(true),
  },
];

/** The untouched stored value of an app-setting key the registry knows. */
export function defaultOf(key: string): string {
  for (const def of SETTINGS) {
    const entry = def.keys.find((k) => k.key === key);
    if (entry) return entry.default;
  }
  throw new Error(`No registry default for app setting "${key}"`);
}

export function defaultBool(key: string): boolean {
  return defaultOf(key) === "true";
}

export function findSetting(id: string): SettingDef | undefined {
  return SETTINGS.find((s) => s.id === id);
}

/** Row to highlight for a setting: its own, or the one that reveals it. */
export function highlightTargets(settingId: string): string[] {
  const def = findSetting(settingId);
  return def?.revealedBy ? [settingId, def.revealedBy] : [settingId];
}

export function settingsInSection(sectionId: string): SettingDef[] {
  return SETTINGS.filter((s) => s.section === sectionId);
}

/** Every app-setting key the registry reads; one list call covers them all. */
export const REGISTRY_KEYS: readonly string[] = Array.from(
  new Set(SETTINGS.flatMap((s) => s.keys.map((k) => k.key))),
);

// ---- Values ---------------------------------------------------------------

/** Stored app settings by key (missing key = untouched). */
export type StoredValues = Readonly<Record<string, string | undefined>>;

function normalize(kind: SettingKind, raw: string): string {
  if (kind === "number") {
    const n = Number(raw);
    return Number.isFinite(n) ? String(n) : raw;
  }
  return raw;
}

function storedOrDefault(values: StoredValues, key: string, fallback: string): string {
  const stored = values[key];
  return stored === undefined || stored === null ? fallback : stored;
}

/** True when the stored value no longer equals the default. */
export function isModified(def: SettingDef, values: StoredValues): boolean {
  if (def.tracked === false) return false;
  return def.keys.some(({ key, default: dflt }) => {
    const current = storedOrDefault(values, key, dflt);
    return normalize(def.kind, current) !== normalize(def.kind, dflt);
  });
}

/** Same check for one app-setting key and the raw value a section holds now. */
export function isKeyModified(key: string, raw: string | null | undefined): boolean {
  for (const def of SETTINGS) {
    const entry = def.keys.find((k) => k.key === key);
    if (!entry) continue;
    if (def.tracked === false) return false;
    const current = raw === null || raw === undefined ? entry.default : raw;
    return normalize(def.kind, current) !== normalize(def.kind, entry.default);
  }
  return false;
}

export function modifiedSettings(values: StoredValues): SettingDef[] {
  return SETTINGS.filter((s) => isModified(s, values));
}

function countBy(values: StoredValues, idOf: (def: SettingDef) => string | undefined): Record<string, number> {
  const counts: Record<string, number> = {};
  for (const def of modifiedSettings(values)) {
    const id = idOf(def);
    if (id) counts[id] = (counts[id] ?? 0) + 1;
  }
  return counts;
}

/** Modified count per page id, only pages with a count above zero. */
export function modifiedCountBySection(values: StoredValues): Record<string, number> {
  return countBy(values, (def) => def.section);
}

/** Modified count per fold of the Advanced page, shown while it is closed. */
export function modifiedCountByPart(values: StoredValues): Record<string, number> {
  return countBy(values, (def) => def.part);
}

export function isResettable(def: SettingDef): boolean {
  return def.resettable !== false;
}

export interface ResetDeps {
  write(key: string, value: string): Promise<void>;
  effects: ResetEffects;
}

/** Put a setting back to its default through the same setter sections use. */
export async function resetSetting(def: SettingDef, deps: ResetDeps): Promise<void> {
  if (!isResettable(def)) return;
  for (const { key, default: dflt } of def.keys) {
    await deps.write(key, dflt);
  }
  await def.afterReset?.(deps.effects);
}

// ---- Search ----------------------------------------------------------------

export type Translate = (key: string, options?: Record<string, unknown>) => string;

/**
 * Registry keys are data, so they can't be checked against the typed i18n
 * resources at compile time; `registry.test.ts` pins that each one resolves.
 */
export function asTranslate(t: unknown): Translate {
  return t as Translate;
}

export interface SearchResultRow {
  def: SettingDef;
  label: string;
  description: string;
  value: string;
  modified: boolean;
}

export interface SearchResultGroup {
  /** Section id to open: a page, a fold of Advanced or a former section. */
  sectionId: string;
  /** "Claude", or "Advanced › Plugins and voice" for a place inside a page. */
  path: string;
  /** Present when the match is the place itself rather than a row. */
  sectionMatch: boolean;
  rows: SearchResultRow[];
}

function haystackIncludes(haystack: string, needle: string): boolean {
  return haystack.toLowerCase().includes(needle);
}

/** Display text for the current value of a setting. */
export function formatSettingValue(def: SettingDef, values: StoredValues, t: Translate): string {
  const first = def.keys[0];
  if (!first) return "";
  const raw = storedOrDefault(values, first.key, first.default);
  if (def.kind === "bool") return raw === "true" ? t("value_on") : t("value_off");
  if (def.optionLabelKeys) {
    const labelKey = def.optionLabelKeys[raw];
    if (labelKey) return t(labelKey);
  }
  if (def.id === "documents-cdn-allowlist") {
    try {
      const hosts: unknown = JSON.parse(raw);
      if (Array.isArray(hosts)) return hosts.join(", ");
    } catch {
      // Not JSON: fall through to the raw value.
    }
  }
  if (def.id === "sound-volume") return `${Math.round(Number(raw) * 100)}%`;
  if (def.kind === "number") return def.unit ? `${raw} ${def.unit}` : raw;
  if (raw === "") return t("value_default");
  return raw;
}

/** Display path of a page, a fold of Advanced or a former section. */
export function sectionPath(sectionId: string, t: Translate): string {
  const page = SETTINGS_SECTIONS.find((s) => s.id === sectionId);
  if (page) return t(page.labelKey);
  const inside = (pageId: string, labelKey: string) => {
    const parent = SETTINGS_SECTIONS.find((s) => s.id === pageId);
    return `${parent ? t(parent.labelKey) : pageId} › ${t(labelKey)}`;
  };
  const part = ADVANCED_PARTS.find((p) => p.id === sectionId);
  if (part) return inside("advanced", part.labelKey);
  const former = FORMER_SECTIONS.find((s) => s.id === sectionId);
  if (former?.labelKeys[0]) return inside(former.page, former.labelKeys[0]);
  return sectionId;
}

/** Places a search can land on: every page, with Advanced split into its folds. */
interface SearchUnit {
  id: string;
  labelKeys: readonly string[];
  keywords: readonly string[];
  settings: readonly SettingDef[];
  /** Former sections whose content is on this page. */
  former: readonly FormerSectionDef[];
}

const SEARCH_UNITS: readonly SearchUnit[] = SETTINGS_SECTIONS.flatMap((page): SearchUnit[] => {
  if (page.id === "advanced") {
    return ADVANCED_PARTS.map((part) => ({
      id: part.id,
      labelKeys: [page.labelKey, part.labelKey, ...(part.legacyLabelKeys ?? [])],
      keywords: part.keywords,
      settings: SETTINGS.filter((s) => s.part === part.id),
      former: [],
    }));
  }
  return [
    {
      id: page.id,
      labelKeys: [page.labelKey, ...(page.legacyLabelKeys ?? [])],
      keywords: page.keywords,
      settings: settingsInSection(page.id),
      former: FORMER_SECTIONS.filter((s) => s.page === page.id),
    },
  ];
});

/** Every label a setting's page had before the merge ("Notifications", …). */
function formerLabelKeys(sectionId: string | undefined): readonly string[] {
  if (!sectionId) return [];
  const former = FORMER_SECTIONS.find((s) => s.id === sectionId);
  if (former) return former.labelKeys;
  const place = [...SETTINGS_SECTIONS, ...ADVANCED_PARTS].find((s) => s.id === sectionId);
  return place?.legacyLabelKeys ?? [];
}

/**
 * Search places and settings. Matches the translated label and description, the
 * page's name (today's and every earlier one) and the keyword aliases, all
 * case-insensitive. Rows whose page matches are listed under it as well.
 * `modifiedOnly` keeps only modified rows and drops matches without a row.
 */
export function searchRegistry(
  query: string,
  values: StoredValues,
  t: Translate,
  options: { modifiedOnly?: boolean } = {},
): SearchResultGroup[] {
  const needle = query.trim().toLowerCase();
  const nameHit = (labelKeys: readonly string[]) =>
    needle !== "" && labelKeys.some((k) => haystackIncludes(t(k), needle));
  const aliasHit = (keywords: readonly string[]) =>
    needle !== "" && keywords.some((k) => haystackIncludes(k, needle));
  const groups: SearchResultGroup[] = [];

  for (const unit of SEARCH_UNITS) {
    const unitNameHit = nameHit(unit.labelKeys);
    const rows: SearchResultRow[] = [];
    for (const def of unit.settings) {
      const modified = isModified(def, values);
      if (options.modifiedOnly && !modified) continue;
      const label = t(def.labelKey);
      const description = def.descKey ? t(def.descKey) : "";
      const rowHit =
        needle === "" ||
        haystackIncludes(label, needle) ||
        haystackIncludes(description, needle) ||
        aliasHit(def.keywords ?? []) ||
        nameHit(formerLabelKeys(def.was));
      if (!rowHit && !unitNameHit) continue;
      rows.push({ def, label, description, value: formatSettingValue(def, values, t), modified });
    }
    // A former section whose content isn't all in the registry (the keyboard
    // list, the storage tools) is offered as a place of its own.
    const formerHits = options.modifiedOnly
      ? []
      : unit.former.filter(
          (f) =>
            (nameHit(f.labelKeys) || aliasHit(f.keywords)) && !rows.some((row) => row.def.was === f.id),
        );
    const unitMatch =
      !options.modifiedOnly &&
      rows.length === 0 &&
      (unitNameHit || (aliasHit(unit.keywords) && formerHits.length === 0));
    if (rows.length > 0 || unitMatch) {
      groups.push({ sectionId: unit.id, path: sectionPath(unit.id, t), sectionMatch: unitMatch, rows });
    }
    for (const f of formerHits) {
      groups.push({ sectionId: f.id, path: sectionPath(f.id, t), sectionMatch: true, rows: [] });
    }
  }
  return groups;
}

export function countResults(groups: readonly SearchResultGroup[]): number {
  return groups.reduce((n, g) => n + Math.max(g.rows.length, g.sectionMatch ? 1 : 0), 0);
}
