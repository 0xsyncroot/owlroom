import { memo, useEffect, useMemo, useState } from "react";
import { mayOpenSessions } from "../sessions/mayOpenSessions";
import { sessionName } from "../sessions/sessionName";
import { Trans, useTranslation } from "react-i18next";
import { SafeTrans } from "../shared/SafeTrans";
import type { TFunction } from "i18next";
import { Button, Icon, Mascot, Surface } from "../ui";
import { executeNewTab } from "../../hotkeys/contextActions";
import { useAppStore } from "../../stores/useAppStore";
import { getHotkeyLabel } from "../../hotkeys/display";
import { isMacHotkeyPlatform } from "../../hotkeys/platform";
import { listChatSessions, restoreChatSession } from "../../services/tauri";
import type { Workspace } from "../../types/workspace";
import type { Repository } from "../../types/repository";
import type { ChatSession } from "../../types/chat";
import { RepoIcon } from "../shared/RepoIcon";
// Reuse the welcome card's visual chrome — same scoped class names, no
// style duplication. CSS modules share scope across consumers of the
// same .module.css file, so importing it here gives us the identical
// card look the user explicitly asked for ("this same screen").
import styles from "../layout/WelcomeEmptyState.module.css";

export interface WorkspaceEmptyTabsProps {
  workspace: Workspace;
  repository: Repository | undefined;
}

/** Format a UTC ISO timestamp as a compact relative label ("just now", "5m
 *  ago", "Apr 12"). Mirrors the Recent Sessions cadence in the reference
 *  design — short enough to fit in a meta column, precise enough to
 *  distinguish today's work from last week's. */
function formatRelative(iso: string, t: TFunction<"chat">): string {
  const then = Date.parse(iso);
  if (Number.isNaN(then)) return "";
  const diffSec = Math.max(0, (Date.now() - then) / 1000);
  if (diffSec < 60) return t("empty_tabs_just_now");
  if (diffSec < 3600) return t("empty_tabs_minutes_ago", { count: Math.floor(diffSec / 60) });
  if (diffSec < 86400) return t("empty_tabs_hours_ago", { count: Math.floor(diffSec / 3600) });
  if (diffSec < 86400 * 7) return t("empty_tabs_days_ago", { count: Math.floor(diffSec / 86400) });
  const d = new Date(iso);
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

/** Empty state shown when a workspace has zero open tabs (no chat sessions,
 *  no diff tabs, no file tabs). The strip's `+` button is still visible
 *  above this card; the card surfaces the keyboard shortcut and a list of
 *  recently archived sessions the user can resume. */
export const WorkspaceEmptyTabs = memo(function WorkspaceEmptyTabs({
  workspace,
  repository,
}: WorkspaceEmptyTabsProps) {
  const { t } = useTranslation("chat");
  const { t: tSidebar } = useTranslation("sidebar");
  const keybindings = useAppStore((s) => s.keybindings);
  const mayOpen = useAppStore((s) => mayOpenSessions(s, workspace.remote_connection_id));
  const isMac = isMacHotkeyPlatform();
  const newTabLabel = getHotkeyLabel("global.new-tab", keybindings, isMac) ?? "⌘T";
  const closeTabLabel = getHotkeyLabel("global.close-tab", keybindings, isMac) ?? "⌘W";
  const fuzzyFinderLabel =
    getHotkeyLabel("global.toggle-fuzzy-finder", keybindings, isMac) ?? "⌘K";

  const addChatSession = useAppStore((s) => s.addChatSession);
  const selectSession = useAppStore((s) => s.selectSession);

  // Pull archived sessions for this workspace so the user can resume one
  // instead of starting fresh. List is small (UI shows the top 5) so a
  // single fetch on mount is cheap; keep the resulting set in component
  // state so the cards can disappear individually as we restore them.
  const [archivedSessions, setArchivedSessions] = useState<ChatSession[]>([]);
  const [restoringId, setRestoringId] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    listChatSessions(workspace.id, true)
      .then((all) => {
        if (cancelled) return;
        const archived = all
          // Only resumable sessions: archived AND has at least one turn.
          // The auto-create-on-close path historically left a trail of
          // empty "New chat" placeholders; surfacing those as resume
          // candidates wastes a row and confuses the user about what's
          // worth coming back to.
          .filter((s) => s.status === "Archived" && s.turn_count > 0)
          .sort((a, b) => {
            // Most-recently archived first — falling back to created_at when
            // archived_at is somehow null (older rows pre-archived_at column).
            const at = a.archived_at ?? a.created_at;
            const bt = b.archived_at ?? b.created_at;
            return bt.localeCompare(at);
          })
          .slice(0, 5);
        setArchivedSessions(archived);
      })
      .catch((err) => {
        console.error("[WorkspaceEmptyTabs] failed to load archived:", err);
      });
    return () => {
      cancelled = true;
    };
  }, [workspace.id]);

  const handleResume = async (session: ChatSession) => {
    if (restoringId) return;
    setRestoringId(session.id);
    try {
      const restored = await restoreChatSession(session.id);
      addChatSession(restored);
      selectSession(workspace.id, restored.id);
    } catch (err) {
      console.error("[WorkspaceEmptyTabs] failed to restore:", err);
    } finally {
      setRestoringId(null);
    }
  };

  // Workspace age — gives the chip a meaningful "still running" stat.
  const workspaceAge = useMemo(
    () => formatRelative(workspace.created_at, t),
    [workspace.created_at, t],
  );
  const totalSessions = useMemo(
    () =>
      archivedSessions.length /* archived shown */ +
      0, /* live sessions = 0 in this view by definition */
    [archivedSessions.length],
  );

  return (
    <div className={styles.welcome}>
      <Surface level={2} className={styles.card}>
        {/* On somebody else's computer nothing is shared here (any more). */}
        <Mascot pose={mayOpen ? "idle" : "offline"} size={64} />
        <div className={styles.header}>
          <h1 className={styles.title}>
            {mayOpen
              ? t("empty_tabs_title", { name: sessionName(null, workspace, null) })
              : t("claude_unshared_title")}
          </h1>
          <p className={styles.subtitle}>
            {mayOpen ? t("empty_tabs_subtitle") : t("claude_unshared_hint")}
          </p>
        </div>

        {repository && (
          <div className={styles.activeProject} aria-disabled="true">
            <span className={styles.activeProjectHead}>
              {repository.icon && (
                <RepoIcon
                  icon={repository.icon}
                  size={14}
                  className={styles.activeProjectIcon}
                />
              )}
              <span className={styles.activeProjectName}>
                {repository.name}
              </span>
              <span className={styles.activeProjectPath}>
                {workspace.worktree_path ?? repository.path}
              </span>
            </span>
            <span className={styles.activeProjectMeta}>
              {workspace.branch_name && (
                <span>
                  <Icon name="branch" size={14} aria-hidden="true" />
                  {workspace.branch_name}
                </span>
              )}
              {workspaceAge && (
                <span>
                  <Icon name="clock" size={14} aria-hidden="true" />
                  {t("empty_tabs_created", { age: workspaceAge })}
                </span>
              )}
              {totalSessions > 0 && (
                <span>
                  <Icon name="chat" size={14} aria-hidden="true" />
                  {t("empty_tabs_past_sessions", { count: totalSessions })}
                </span>
              )}
            </span>
          </div>
        )}

        {mayOpen ? (
          <div className={styles.actions}>
            <Button variant="primary" icon={<Icon name="add" size={14} />} onClick={() => executeNewTab()}>
              {t("empty_tabs_new_session")}
            </Button>
          </div>
        ) : (
          <p className={styles.subtitle}>{tSidebar("session_only_host_opens")}</p>
        )}

        {archivedSessions.length > 0 && (
          <section className={styles.section}>
            <h2 className={styles.sectionLabel}>{t("empty_tabs_recent_sessions")}</h2>
            <ul className={styles.projectList}>
              {archivedSessions.map((session) => (
                <li key={session.id}>
                  <button
                    type="button"
                    className={styles.projectRow}
                    onClick={() => handleResume(session)}
                    disabled={restoringId !== null}
                    title={t("empty_tabs_resume", { name: sessionName(session, null, null) })}
                  >
                    <Icon name="clock"
                      size={14}
                      className={styles.projectRowIcon}
                      aria-hidden="true"
                    />
                    <span className={styles.projectRowBody}>
                      <span className={styles.projectRowName}>
                        {sessionName(session, null, null)}
                      </span>
                      <span className={styles.projectRowPath}>
                        {t("empty_tabs_archived", {
                          age: formatRelative(
                            session.archived_at ?? session.created_at,
                            t,
                          ),
                        })}
                      </span>
                    </span>
                    <span className={styles.projectRowMeta}>
                      <span>
                        {t("empty_tabs_turns", { count: session.turn_count })}
                      </span>
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          </section>
        )}

        {mayOpen && (
          <section className={styles.section}>
            <h2 className={styles.sectionLabel}>{t("empty_tabs_tips")}</h2>
            <ul className={styles.tips}>
              <li>
                <Icon name="shortcut" size={14} className={styles.tipIcon} />
                <span>
                  <SafeTrans
                    i18nKey="empty_tabs_tip_new_tab"
                    ns="chat"
                    values={{ shortcut: newTabLabel }}
                    components={{ kbd: <kbd className={styles.kbd} /> }}
                  />
                </span>
              </li>
              <li>
                <Icon name="close" size={14} className={styles.tipIcon} />
                <span>
                  <SafeTrans
                    i18nKey="empty_tabs_tip_close_tab"
                    ns="chat"
                    values={{ shortcut: closeTabLabel }}
                    components={{ kbd: <kbd className={styles.kbd} /> }}
                  />
                </span>
              </li>
              <li>
                <Icon name="repository" size={14} className={styles.tipIcon} />
                <span>
                  <Trans
                    i18nKey="empty_tabs_tip_plus"
                    ns="chat"
                    components={{ strong: <strong /> }}
                  />
                </span>
              </li>
              <li>
                <Icon name="clock" size={14} className={styles.tipIcon} />
                <span>
                  <SafeTrans
                    i18nKey="empty_tabs_tip_fuzzy_finder"
                    ns="chat"
                    values={{ shortcut: fuzzyFinderLabel }}
                    components={{ kbd: <kbd className={styles.kbd} /> }}
                  />
                </span>
              </li>
            </ul>
          </section>
        )}
      </Surface>
    </div>
  );
});
