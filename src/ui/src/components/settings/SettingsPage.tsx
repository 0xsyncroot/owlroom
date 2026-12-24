import { lazy, Suspense, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { SettingsSidebar } from "./SettingsSidebar";
import { SettingsToolbar, type SettingsScope } from "./SettingsToolbar";
import { SettingsSearchResults } from "./SettingsSearchResults";
import { BoundedScrollPane } from "../shared/BoundedScrollPane";
import {
  REPO_SECTION_PREFIX,
  asTranslate,
  findSetting,
  highlightTargets,
  modifiedCountByPart,
  modifiedCountBySection,
  modifiedSettings,
  resolveSection,
  searchRegistry,
  sectionHasRepoScope,
} from "./registry";
import type { PartRequest } from "./pages/AdvancedPage";
import { AUTH_SETTINGS_FOCUS } from "../auth/claudeAuth";
import { resetRegistrySetting, useStoredSettings } from "./useStoredSettings";
import styles from "./Settings.module.css";
import pageStyles from "./SettingsPage.module.css";

// Each page is split into its own chunk so cold start doesn't pay for settings
// the user may never open. The first navigation to a page fetches its chunk;
// subsequent navigations are cache hits.
const GeneralPage = lazy(() =>
  import("./pages/GeneralPage").then((m) => ({ default: m.GeneralPage })),
);
const ClaudePage = lazy(() =>
  import("./pages/ClaudePage").then((m) => ({ default: m.ClaudePage })),
);
const ClaudeCodePluginsSettings = lazy(() =>
  import("./sections/ClaudeCodePluginsSettings").then((m) => ({
    default: m.ClaudeCodePluginsSettings,
  })),
);
const ModelSettings = lazy(() =>
  import("./sections/ModelSettings").then((m) => ({ default: m.ModelSettings })),
);
const OtherAgentsPage = lazy(() =>
  import("./pages/OtherAgentsPage").then((m) => ({ default: m.OtherAgentsPage })),
);
const PinnedPromptsSettings = lazy(() =>
  import("./sections/PinnedPromptsSettings").then((m) => ({
    default: m.PinnedPromptsSettings,
  })),
);
const GitPage = lazy(() => import("./pages/GitPage").then((m) => ({ default: m.GitPage })));
const AppearancePage = lazy(() =>
  import("./pages/AppearancePage").then((m) => ({ default: m.AppearancePage })),
);
const KeyboardNotificationsPage = lazy(() =>
  import("./pages/KeyboardNotificationsPage").then((m) => ({
    default: m.KeyboardNotificationsPage,
  })),
);
const AdvancedPage = lazy(() =>
  import("./pages/AdvancedPage").then((m) => ({ default: m.AdvancedPage })),
);
const RepoSettings = lazy(() =>
  import("./sections/RepoSettings").then((m) => ({ default: m.RepoSettings })),
);

function PageContent({
  page,
  scopeRepoId,
  scopeRepoPath,
  partRequest,
  modifiedByPart,
}: {
  /** A page id from `resolveSection`, or `repo:<id>`. */
  page: string;
  /** Repository chosen with the scope switch; null means all repositories. */
  scopeRepoId: string | null;
  scopeRepoPath?: string;
  partRequest: PartRequest | null;
  modifiedByPart: Record<string, number>;
}) {
  if (page.startsWith(REPO_SECTION_PREFIX))
    return <RepoSettings repoId={page.slice(REPO_SECTION_PREFIX.length)} />;
  if (page === "claude") return <ClaudePage />;
  if (page === "claude-code-plugins") return <ClaudeCodePluginsSettings />;
  if (page === "models") return <ModelSettings />;
  if (page === "other-agents") return <OtherAgentsPage />;
  if (page === "pinned-prompts")
    return <PinnedPromptsSettings repoId={scopeRepoId} repoPath={scopeRepoPath} />;
  if (page === "git") return <GitPage />;
  if (page === "appearance") return <AppearancePage />;
  if (page === "keyboard-notifications") return <KeyboardNotificationsPage />;
  if (page === "advanced")
    return <AdvancedPage request={partRequest} modifiedCounts={modifiedByPart} />;
  return <GeneralPage />;
}

/** Scroll to a setting row and flash it once the section has rendered it. */
function useRowHighlight(settingId: string | null, onDone: () => void) {
  useEffect(() => {
    if (!settingId) return;
    const targets = highlightTargets(settingId);
    let tries = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let target: HTMLElement | null = null;
    const attempt = () => {
      for (const id of targets) {
        target = document.querySelector<HTMLElement>(`[data-setting-id="${id}"]`);
        if (target) break;
      }
      if (target) {
        // A row goes to the middle; a whole part starts at the top.
        const tall = target.offsetHeight > window.innerHeight / 2;
        target.scrollIntoView?.({ block: tall ? "start" : "center" });
        target.dataset.highlight = "true";
        timer = setTimeout(() => {
          if (target) delete target.dataset.highlight;
          onDone();
        }, 1800);
        return;
      }
      // On a busy machine the page itself may take seconds to load. Only once
      // it is there does a row that is missing count as missing.
      if (!document.querySelector("[data-page-loading]")) tries += 1;
      if (tries < 20) timer = setTimeout(attempt, 100);
      else onDone();
    };
    attempt();
    return () => {
      clearTimeout(timer);
      if (target) delete target.dataset.highlight;
    };
  }, [settingId, onDone]);
}

export function SettingsPage() {
  const storedSection = useAppStore((s) => s.settingsSection);
  const settingsFocus = useAppStore((s) => s.settingsFocus);
  // Sign-in moved to the Claude page; its focus request still names the page
  // the providers are on. Kept in the store, since the focus is used up once.
  const wantsSignIn = settingsFocus === AUTH_SETTINGS_FOCUS;
  const settingsSection = wantsSignIn ? "claude" : storedSection;
  useEffect(() => {
    if (wantsSignIn) useAppStore.setState({ settingsSection: "claude" });
  }, [wantsSignIn]);
  const setSettingsSection = useAppStore((s) => s.setSettingsSection);
  const repositories = useAppStore((s) => s.repositories);
  const activeRepositoryId = useAppStore((s) => {
    const ws = s.workspaces.find((w) => w.id === s.selectedWorkspaceId);
    return ws?.repository_id ?? null;
  });
  const { t } = useTranslation("settings");
  const { t: tCommon } = useTranslation("common");

  const [query, setQuery] = useState("");
  const [modifiedOnly, setModifiedOnly] = useState(false);
  const [scope, setScope] = useState<SettingsScope>("all");
  // The stored id may be one from before the pages were merged.
  const target = useMemo(() => resolveSection(settingsSection), [settingsSection]);
  const page = target.page;
  const [highlightId, setHighlightId] = useState<string | null>(target.anchor);
  const [partRequest, setPartRequest] = useState<PartRequest | null>(
    target.part ? { part: target.part, seq: 0 } : null,
  );
  // Any section change (nav click, /config, a search hit) leaves search mode,
  // so the nav never appears dead while results are still on screen.
  const [seenSection, setSeenSection] = useState(settingsSection);
  const goTo = (section: string | null, settingId?: string) => {
    const next = resolveSection(section);
    setSeenSection(section);
    setQuery("");
    setModifiedOnly(false);
    setHighlightId(settingId ?? next.anchor);
    if (next.part) {
      const { part } = next;
      setPartRequest((prev) => ({ part, seq: (prev?.seq ?? 0) + 1 }));
    }
  };
  if (seenSection !== settingsSection) goTo(settingsSection);
  const clearHighlight = useCallback(() => setHighlightId(null), []);
  useRowHighlight(highlightId, clearHighlight);

  // A page opens at its top; an anchor scrolls further once it is on screen.
  const paneRef = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (paneRef.current) paneRef.current.scrollTop = 0;
  }, [page]);

  const { values } = useStoredSettings(`${page}:${query.trim() !== "" || modifiedOnly}`);
  const modifiedCounts = useMemo(() => modifiedCountBySection(values), [values]);
  const modifiedByPart = useMemo(() => modifiedCountByPart(values), [values]);
  const modifiedTotal = useMemo(() => modifiedSettings(values).length, [values]);

  // The repository the scope switch names: the active workspace's repository,
  // or the first one when none is open.
  const repoPage = page.startsWith(REPO_SECTION_PREFIX);
  const pageRepoId = repoPage ? page.slice(REPO_SECTION_PREFIX.length) : null;
  const scopeRepo = useMemo(
    () =>
      repositories.find((r) => r.id === (pageRepoId ?? activeRepositoryId)) ??
      repositories[0] ??
      null,
    [repositories, pageRepoId, activeRepositoryId],
  );

  const searching = query.trim() !== "" || modifiedOnly;
  const tr = useMemo(() => asTranslate(t), [t]);
  const groups = useMemo(
    () => (searching ? searchRegistry(query, values, tr, { modifiedOnly }) : []),
    [searching, query, values, tr, modifiedOnly],
  );

  const open = (sectionId: string, settingId?: string) => {
    goTo(sectionId, settingId);
    setSettingsSection(sectionId);
  };

  const reset = useCallback((settingId: string) => {
    const def = findSetting(settingId);
    if (def) void resetRegistrySetting(def);
  }, []);

  // Where the scope switch applies (decision D1): sections with per-repo
  // storage. On a repository page "All repositories" opens the global home of
  // its overrides (Git and worktrees); on Pinned prompts it widens the list.
  const showScope = !searching && sectionHasRepoScope(page) && scopeRepo !== null;
  const scopeProp = showScope && scopeRepo
    ? {
        value: (repoPage ? "repo" : scope) as SettingsScope,
        onChange: (next: SettingsScope) => {
          if (repoPage) {
            if (next === "all") setSettingsSection("git");
          } else {
            setScope(next);
          }
        },
        repoName: scopeRepo.name,
      }
    : undefined;

  const wide = !searching && page === "pinned-prompts";

  return (
    <div className={styles.container}>
      <div className={styles.dragRegion} data-tauri-drag-region />
      <SettingsSidebar activeId={page} modifiedCounts={modifiedCounts} />
      <div className={styles.contentArea}>
        <BoundedScrollPane ref={paneRef} className={styles.content}>
          <div className={wide ? pageStyles.pageWide : pageStyles.page}>
            <SettingsToolbar
              query={query}
              onQueryChange={setQuery}
              modifiedOnly={modifiedOnly}
              onModifiedOnlyChange={setModifiedOnly}
              modifiedTotal={modifiedTotal}
              scope={scopeProp}
              autoFocusSearch={settingsFocus === null}
            />
            {searching ? (
              <SettingsSearchResults
                groups={groups}
                onOpen={open}
                onReset={reset}
                modifiedOnly={modifiedOnly}
              />
            ) : (
              <Suspense
                fallback={
                  <div
                    role="status"
                    aria-live="polite"
                    aria-busy="true"
                    data-page-loading=""
                    style={{ padding: "1rem", color: "var(--text-dim)" }}
                  >
                    {tCommon("loading")}
                  </div>
                }
              >
                <PageContent
                  page={page}
                  scopeRepoId={scope === "repo" ? (scopeRepo?.id ?? null) : null}
                  scopeRepoPath={scope === "repo" ? scopeRepo?.path : undefined}
                  partRequest={partRequest}
                  modifiedByPart={modifiedByPart}
                />
              </Suspense>
            )}
          </div>
        </BoundedScrollPane>
        <div className={styles.attributionBar}>{t("attribution")}</div>
      </div>
    </div>
  );
}
