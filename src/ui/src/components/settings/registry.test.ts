import { describe, expect, it, vi } from "vitest";
import en from "../../locales/en/settings.json";
import { useAppStore } from "../../stores/useAppStore";
import { CONFIG_SECTIONS } from "../chat/nativeSlashCommands";
import { DEFAULT_LIGHT_THEME_ID, DEFAULT_THEME_ID } from "../../styles/themes";
import { TERMINAL_FONT_SIZE_DEFAULT, UI_FONT_SIZE_DEFAULT } from "../../utils/fontSettings";
import {
  REGISTRY_KEYS,
  ADVANCED_PARTS,
  FORMER_SECTIONS,
  SETTINGS,
  SETTINGS_SECTIONS,
  countResults,
  defaultOf,
  findSetting,
  isKeyModified,
  isModified,
  modifiedCountByPart,
  modifiedCountBySection,
  resetSetting,
  resolveSection,
  searchRegistry,
  sectionHasRepoScope,
  type ResetEffects,
  type StoredValues,
} from "./registry";

const dict = en as Record<string, string>;
const t = (key: string) => dict[key] ?? key;

// Every section id that a release ever used, with the page and the place on it
// that opens now. Deep links, `/config <section>` and saved state use them.
const LEGACY_SECTIONS: Record<string, { page: string; part?: string; anchor?: string }> = {
  general: { page: "general" },
  apps: { page: "general", anchor: "section-apps" },
  cli: { page: "general", anchor: "section-cli" },
  help: { page: "general", anchor: "section-help" },
  // The two pages that are gone, and one that never had more than a switch.
  automation: { page: "general" },
  usage: { page: "general" },
  "claude-flags": { page: "claude", anchor: "section-claude-flags" },
  "claude-code-plugins": { page: "claude-code-plugins" },
  models: { page: "models" },
  "new-chat-defaults": { page: "models", anchor: "default-model" },
  documents: { page: "other-agents", anchor: "documents-enabled" },
  experimental: { page: "other-agents", anchor: "claudette-mcp" },
  "pinned-prompts": { page: "pinned-prompts" },
  git: { page: "git" },
  storage: { page: "git", anchor: "section-storage" },
  appearance: { page: "appearance" },
  editor: { page: "appearance", anchor: "section-editor" },
  keyboard: { page: "keyboard-notifications", anchor: "section-keyboard" },
  notifications: { page: "keyboard-notifications", anchor: "section-notifications" },
  environment: { page: "advanced", part: "environment", anchor: "part-environment" },
  plugins: { page: "advanced", part: "plugins", anchor: "part-plugins" },
  community: { page: "advanced", part: "community", anchor: "part-community" },
  factories: { page: "advanced", part: "factories", anchor: "part-factories" },
  diagnostics: { page: "advanced", part: "diagnostics", anchor: "part-diagnostics" },
};

/** Settings taken out because nothing read them. */
const REMOVED_SETTINGS = [
  "update-channel",
  "default-thinking",
  "team-agent-session-tabs",
  "default-chrome",
  "documents-claude-artifacts",
];

function effects(): ResetEffects {
  return {
    setDefaultAgentBackendId: vi.fn(),
    normalizeDefaultsForModel: vi.fn(() => Promise.resolve()),
    setClaudetteTerminalEnabled: vi.fn(),
    setClaudeDefaultView: vi.fn(),
    setUiFontSize: vi.fn(),
    setTerminalFontSize: vi.fn(),
    setToolDisplayMode: vi.fn(),
    setExtendedToolCallOutput: vi.fn(),
    setRichBlocksEnabled: vi.fn(),
    setFactorySubagentNotifications: vi.fn(),
    setShowSidebarRunningCommands: vi.fn(),
    setEditorGitGutterBase: vi.fn(),
    setEditorMinimapEnabled: vi.fn(),
    setRevealActiveFileInTree: vi.fn(),
    setClaudetteMcpEnabled: vi.fn(),
    setProjectViewIssuesPrsEnabled: vi.fn(),
    changeLanguage: vi.fn(),
  };
}

describe("sections", () => {
  it("lists the ten pages of the design, in order", () => {
    expect(SETTINGS_SECTIONS.map((s) => s.id)).toEqual([
      "general",
      "claude",
      "claude-code-plugins",
      "models",
      "other-agents",
      "pinned-prompts",
      "git",
      "appearance",
      "keyboard-notifications",
      "advanced",
    ]);
  });

  it("lists the folds of Advanced, in order", () => {
    expect(ADVANCED_PARTS.map((p) => p.id)).toEqual([
      "environment",
      "plugins",
      "community",
      "factories",
      "documents-cdn",
      "tray-icon",
      "coclaude-terminal",
      "diagnostics",
    ]);
  });

  it.each(Object.entries(LEGACY_SECTIONS))("opens the old section %s", (id, expected) => {
    expect(resolveSection(id)).toEqual({
      page: expected.page,
      part: expected.part ?? null,
      anchor: expected.anchor ?? null,
    });
  });

  it("opens every section `/config` offers on a page that exists", () => {
    const pages = SETTINGS_SECTIONS.map((s) => s.id);
    for (const id of CONFIG_SECTIONS) {
      expect(LEGACY_SECTIONS[id] ?? pages.includes(id), id).toBeTruthy();
      expect(pages).toContain(resolveSection(id).page);
    }
  });

  it("leaves project pages alone and opens General for anything unknown", () => {
    expect(resolveSection("repo:abc")).toEqual({ page: "repo:abc", part: null, anchor: null });
    for (const id of [null, undefined, "", "nope"]) expect(resolveSection(id).page).toBe("general");
  });

  it("resolves every label key in English", () => {
    for (const s of [...SETTINGS_SECTIONS, ...ADVANCED_PARTS]) {
      expect(dict[s.labelKey], s.id).toBeTruthy();
      for (const key of s.legacyLabelKeys ?? []) expect(dict[key], key).toBeTruthy();
    }
    for (const p of ADVANCED_PARTS) expect(dict[p.descKey], p.id).toBeTruthy();
    for (const f of FORMER_SECTIONS) {
      for (const key of f.labelKeys) expect(dict[key], key).toBeTruthy();
    }
  });

  it("only offers the repository scope where per-repo storage exists", () => {
    expect(sectionHasRepoScope("pinned-prompts")).toBe(true);
    expect(sectionHasRepoScope("repo:abc")).toBe(true);
    expect(sectionHasRepoScope("appearance")).toBe(false);
    expect(sectionHasRepoScope("other-agents")).toBe(false);
  });
});

describe("settings", () => {
  it("points every setting at a known section with resolvable text", () => {
    const sectionIds = SETTINGS_SECTIONS.map((s) => s.id);
    const ids = new Set<string>();
    for (const def of SETTINGS) {
      expect(sectionIds).toContain(def.section);
      // A row of Advanced names its fold; no other row has one.
      expect(def.part !== undefined, def.id).toBe(def.section === "advanced");
      if (def.part) expect(ADVANCED_PARTS.map((p) => p.id)).toContain(def.part);
      expect(dict[def.labelKey], def.id).toBeTruthy();
      if (def.descKey) expect(dict[def.descKey], def.id).toBeTruthy();
      for (const v of Object.values(def.optionLabelKeys ?? {})) {
        expect(["value_on", "value_off"].includes(v) || dict[v], `${def.id}:${v}`).toBeTruthy();
      }
      expect(ids.has(def.id)).toBe(false);
      ids.add(def.id);
    }
    expect(REGISTRY_KEYS.length).toBeGreaterThan(20);
  });

  it("no longer lists the settings that changed nothing", () => {
    for (const id of REMOVED_SETTINGS) expect(findSetting(id), id).toBeUndefined();
  });

  it("treats a missing key as the default and a changed one as modified", () => {
    const def = findSetting("documents-enabled")!;
    expect(isModified(def, {})).toBe(false);
    expect(isModified(def, { documents_enabled: "true" })).toBe(false);
    expect(isModified(def, { documents_enabled: "false" })).toBe(true);
  });

  it("compares numbers numerically", () => {
    const def = findSetting("sound-volume")!;
    expect(isModified(def, { cesp_volume: "1" })).toBe(false);
    expect(isModified(def, { cesp_volume: "0.50" })).toBe(true);
  });

  it("is modified when any key of a multi-key setting differs", () => {
    const def = findSetting("default-model")!;
    expect(isModified(def, { default_model: "opus" })).toBe(false);
    expect(isModified(def, { default_agent_backend: "codex" })).toBe(true);
    expect(isModified(def, { default_model: "sonnet" })).toBe(true);
  });

  it("answers per-key for section-held values", () => {
    expect(isKeyModified("default_plan_mode", "true")).toBe(true);
    expect(isKeyModified("default_plan_mode", "false")).toBe(false);
    expect(isKeyModified("default_plan_mode", null)).toBe(false);
    expect(isKeyModified("no_such_key", "x")).toBe(false);
  });

  it("counts modified settings per section", () => {
    const values: StoredValues = {
      default_plan_mode: "true",
      default_fast_mode: "true",
      editor_minimap_enabled: "true",
    };
    expect(modifiedCountBySection(values)).toEqual({
      "other-agents": 2,
      appearance: 1,
    });
  });

  it("counts modified settings per fold of Advanced", () => {
    const values: StoredValues = { tray_icon_style: "color", default_plan_mode: "true" };
    expect(modifiedCountBySection(values)).toEqual({ advanced: 1, "other-agents": 1 });
    expect(modifiedCountByPart(values)).toEqual({ "tray-icon": 1 });
  });

  it("resets through the setter and the store sync", async () => {
    const write = vi.fn().mockResolvedValue(undefined);
    const fx = effects();
    await resetSetting(findSetting("default-model")!, { write, effects: fx });
    expect(write).toHaveBeenCalledWith("default_model", "opus");
    expect(write).toHaveBeenCalledWith("default_agent_backend", "anthropic");
    expect(fx.setDefaultAgentBackendId).toHaveBeenCalledWith("anthropic");

    write.mockClear();
    await resetSetting(findSetting("ui-font-size")!, { write, effects: fx });
    expect(write).toHaveBeenCalledWith("ui_font_size", "13");
    expect(fx.setUiFontSize).toHaveBeenCalledWith(13);
  });
});

// One test per section that holds registry settings: the registry default
// equals what the section used before (its store default, constant or
// useState initial value).
describe("registry defaults match the sections", () => {
  const store = () => useAppStore.getInitialState();

  it("new chat defaults (ModelSettings and OtherAgentDefaults useState initial values)", () => {
    expect(defaultOf("default_model")).toBe("opus");
    expect(defaultOf("default_agent_backend")).toBe("anthropic");
    expect(store().defaultAgentBackendId).toBe(defaultOf("default_agent_backend"));
    expect(defaultOf("default_effort")).toBe("auto");
    expect(defaultOf("default_show_thinking")).toBe("false");
    expect(defaultOf("default_plan_mode")).toBe("false");
    expect(defaultOf("default_fast_mode")).toBe("false");
  });

  it("general (GeneralSettings useState initial values and store)", () => {
    expect(defaultOf("tray_enabled")).toBe("true");
    expect(defaultOf("tray_icon_style")).toBe("auto");
    expect(defaultOf("archive_on_merge")).toBe("false");
    expect(defaultOf("language")).toBe("en");
    expect(store().claudeDefaultView).toBe(defaultOf("claude_session_view"));
    expect(String(store().claudetteTerminalEnabled)).toBe(defaultOf("claudette_terminal_enabled"));
  });

  it("appearance (settings slice)", () => {
    expect(defaultOf("ui_font_size")).toBe(String(UI_FONT_SIZE_DEFAULT));
    expect(defaultOf("terminal_font_size")).toBe(String(TERMINAL_FONT_SIZE_DEFAULT));
    expect(String(store().uiFontSize)).toBe(defaultOf("ui_font_size"));
    expect(String(store().terminalFontSize)).toBe(defaultOf("terminal_font_size"));
    expect(store().toolDisplayMode).toBe(defaultOf("tool_display_mode"));
    expect(String(store().extendedToolCallOutput)).toBe(defaultOf("extended_tool_call_output"));
    expect(String(store().richBlocksEnabled)).toBe(defaultOf("rich_blocks_enabled"));
    expect(String(store().showSidebarRunningCommands)).toBe(
      defaultOf("show_sidebar_running_commands"),
    );
  });

  it("editor (settings slice)", () => {
    expect(store().editorGitGutterBase).toBe(defaultOf("editor_git_gutter_base"));
    expect(String(store().editorMinimapEnabled)).toBe(defaultOf("editor_minimap_enabled"));
    expect(String(store().revealActiveFileInTree)).toBe(
      defaultOf("editor_reveal_active_file_in_tree"),
    );
  });

  it("experimental (settings slice)", () => {
    expect(String(store().claudetteMcpEnabled)).toBe(defaultOf("claudette_mcp_enabled"));
  });

  it("documents (core defaults in src/documents/settings.rs)", () => {
    expect(defaultOf("documents_enabled")).toBe("true");
    expect(JSON.parse(defaultOf("documents_cdn_allowlist"))).toEqual([
      "cdn.jsdelivr.net",
      "cdnjs.cloudflare.com",
      "unpkg.com",
    ]);
    // Compact, so a list saved back to the defaults reads as untouched.
    expect(defaultOf("documents_cdn_allowlist")).toBe(
      JSON.stringify(JSON.parse(defaultOf("documents_cdn_allowlist"))),
    );
    const allowlist = findSetting("documents-cdn-allowlist")!;
    expect(isModified(allowlist, {})).toBe(false);
    expect(isModified(allowlist, { documents_cdn_allowlist: '["unpkg.com"]' })).toBe(true);
    expect(searchRegistry("jsdelivr", {}, t).flatMap((g) => g.rows.map((r) => r.def.id))).toContain(
      "documents-cdn-allowlist",
    );
  });

  it("documents reset writes the core defaults", async () => {
    const write = vi.fn().mockResolvedValue(undefined);
    await resetSetting(findSetting("documents-cdn-allowlist")!, { write, effects: effects() });
    expect(write).toHaveBeenCalledWith(
      "documents_cdn_allowlist",
      '["cdn.jsdelivr.net","cdnjs.cloudflare.com","unpkg.com"]',
    );
  });

  it("git (GitSettings useState initial values)", () => {
    expect(defaultOf("git_delete_branch_on_archive")).toBe("false");
    expect(defaultOf("ci_auto_fix_enabled")).toBe("false");
    expect(defaultOf("ci_auto_fix_cooldown_seconds")).toBe("300");
  });

  it("theme (settings slice and DEFAULT_THEME_ID)", () => {
    expect(defaultOf("theme_mode")).toBe(store().themeMode);
    expect(defaultOf("theme_dark")).toBe(DEFAULT_THEME_ID);
    expect(defaultOf("theme_dark")).toBe(store().themeDark);
    expect(defaultOf("theme_light")).toBe(DEFAULT_LIGHT_THEME_ID);
    expect(defaultOf("theme_light")).toBe(store().themeLight);
  });

  it("project view and providers", () => {
    expect(defaultOf("project_view_issues_prs_enabled")).toBe(String(store().projectViewIssuesPrsEnabled));
    expect(defaultOf("codex_enabled")).toBe(String(store().codexEnabled));
    expect(defaultOf("antigravity_enabled")).toBe(String(store().antigravityEnabled));
    expect(defaultOf("alternative_backends_enabled")).toBe(String(store().alternativeBackendsEnabled));
  });

  it("storage (StorageSettings retention, mirrors DEFAULT_CHECKPOINT_RETENTION_COUNT in src/snapshot.rs)", () => {
    expect(defaultOf("checkpoint_retention_count")).toBe("50");
  });

  it("notifications (NotificationsSettings useState initial values)", () => {
    expect(defaultOf("sound_source")).toBe("system");
    expect(Number(defaultOf("cesp_volume")) * 100).toBe(100);
    expect(defaultOf("cesp_muted")).toBe("false");
    expect(defaultOf("notification_command")).toBe("");
  });
});

describe("searchRegistry", () => {
  it("matches a setting label", () => {
    const groups = searchRegistry("minimap", {}, t);
    expect(groups.map((g) => g.sectionId)).toEqual(["appearance"]);
    expect(groups[0].rows.map((r) => r.def.id)).toEqual(["editor-minimap"]);
    expect(groups[0].path).toBe("Appearance and editor");
  });

  it("matches a setting description", () => {
    const groups = searchRegistry("small overview", {}, t);
    expect(groups[0].rows[0].def.id).toBe("editor-minimap");
  });

  it("matches keyword aliases on settings and sections", () => {
    expect(searchRegistry("opus", {}, t)[0].rows.map((r) => r.def.id)).toContain("default-model");
    const flags = searchRegistry("settings json", {}, t);
    expect(flags.map((g) => g.sectionId)).toContain("claude-flags");
  });

  it("finds the Antigravity switch by name and by its CLI", () => {
    for (const query of ["antigravity", "agy"]) {
      const rows = searchRegistry(query, {}, t).flatMap((g) => g.rows.map((r) => r.def.id));
      expect(rows).toContain("antigravity");
    }
  });

  it("finds every setting under its page's name and under its former one", () => {
    const page = (id: string) => dict[SETTINGS_SECTIONS.find((s) => s.id === id)!.labelKey];
    const found = (query: string) =>
      searchRegistry(query, {}, t).flatMap((g) => g.rows.map((r) => r.def.id));
    for (const def of SETTINGS) {
      expect(found(page(def.section)), `${def.id} by its page`).toContain(def.id);
      const part = ADVANCED_PARTS.find((p) => p.id === def.part);
      if (part) expect(found(dict[part.labelKey]), `${def.id} by its fold`).toContain(def.id);
      const former = FORMER_SECTIONS.find((f) => f.id === def.was);
      for (const key of former?.labelKeys ?? []) {
        expect(found(dict[key]), `${def.id} by "${dict[key]}"`).toContain(def.id);
      }
    }
  });

  it("finds a former section by each of its names, even without a row of its own", () => {
    for (const former of FORMER_SECTIONS) {
      for (const key of former.labelKeys) {
        const groups = searchRegistry(dict[key], {}, t);
        const hit = groups.some((g) => resolveSection(g.sectionId).page === former.page);
        expect(hit, `${former.id} by "${dict[key]}"`).toBe(true);
      }
    }
    expect(searchRegistry("storage", {}, t).map((g) => g.sectionId)).toContain("storage");
    expect(searchRegistry("help", {}, t).find((g) => g.sectionId === "help")?.path).toBe(
      "General › Help",
    );
  });

  it("names the fold a result of Advanced is in", () => {
    const group = searchRegistry("tray icon", {}, t).find((g) => g.sectionId === "tray-icon");
    expect(group?.path).toBe("Advanced › Tray icon");
    expect(group?.rows.map((r) => r.def.id)).toEqual(["tray-icon-style"]);
  });

  it("reports section-only matches without rows", () => {
    const groups = searchRegistry("pinned", {}, t);
    expect(groups.some((g) => g.sectionId === "pinned-prompts" && g.sectionMatch)).toBe(true);
    expect(countResults(groups)).toBeGreaterThan(0);
  });

  it("returns nothing for a miss", () => {
    expect(searchRegistry("zzzzqqq", {}, t)).toEqual([]);
  });

  it("shows the current value and the modified flag", () => {
    const groups = searchRegistry("ui font size", { ui_font_size: "15" }, t);
    const row = groups[0].rows[0];
    expect(row.value).toBe("15 px");
    expect(row.modified).toBe(true);
  });

  it("modified-only keeps changed settings and drops section matches", () => {
    const values: StoredValues = { default_plan_mode: "true" };
    const groups = searchRegistry("", values, t, { modifiedOnly: true });
    expect(groups).toHaveLength(1);
    expect(groups[0].rows.map((r) => r.def.id)).toEqual(["default-plan-mode"]);
    expect(searchRegistry("editor", values, t, { modifiedOnly: true })).toEqual([]);
  });
});
