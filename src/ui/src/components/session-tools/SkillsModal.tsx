import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { listSlashCommands, type SlashCommand } from "../../services/tauri/slashCommands";
import { useAppStore } from "../../stores/useAppStore";
import { putBack } from "../claude-chat/draftBox";
import { chooseView } from "../claude-chat/sessionView";
import { agentName, useSessionAgent } from "../claude-session/sessionAgent";
import { openSession } from "../sessions/sessionActions";
import { SessionToolDialog, useToolSession } from "./SessionToolDialog";
import { skillGroups } from "./sessionTools";
import styles from "./SessionTools.module.css";

/** The skills that a session has, by where they come from. A click writes the
 *  name into the message box. */
export function SkillsModal() {
  const { t } = useTranslation("panel");
  const { sessionId, workspaceId } = useToolSession();
  const holder = useSessionAgent(sessionId);
  const agent = agentName(holder);
  const projectPath = useAppStore((s) => {
    const workspace = s.workspaces.find((w) => w.id === workspaceId);
    return s.repositories.find((r) => r.id === workspace?.repository_id)?.path;
  });
  const [found, setFound] = useState<SlashCommand[] | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<unknown>(null);
  const [query, setQuery] = useState("");
  const load = useCallback(() => {
    setLoading(true);
    setError(null);
    listSlashCommands(projectPath, workspaceId, sessionId)
      .then((all) => setFound(all ?? []), setError)
      .finally(() => setLoading(false));
  }, [projectPath, workspaceId, sessionId]);
  useEffect(load, [load]);

  const sign = holder === "codex" ? "$" : "/";
  const use = (skill: SlashCommand) => {
    const store = useAppStore.getState();
    store.closeModal();
    putBack(sessionId, `${sign}${skill.name} `);
    store.updateClaudeView(sessionId, (view) => chooseView(view, "chat"));
    openSession(workspaceId, sessionId);
  };
  const groups = skillGroups(found ?? [], query);
  const total = found && skillGroups(found, "").reduce((n, { skills }) => n + skills.length, 0);
  return (
    <SessionToolDialog
      title={t("skills")}
      about={t("skills_about", { agent })}
      workspaceId={workspaceId}
      count={total}
      loading={loading}
      error={error}
      texts={{
        failed: t("skills_failed", { agent }),
        loading: t("skills_loading"),
        none: t("skills_none"),
      }}
      onReload={load}
    >
      <input
        type="search"
        className={styles.search}
        placeholder={t("skills_search")}
        aria-label={t("skills_search")}
        value={query}
        autoFocus
        onChange={(e) => setQuery(e.target.value)}
      />
      {groups.length === 0 && <p className={styles.quiet}>{t("skills_no_match")}</p>}
      {groups.map(({ group, skills }) => (
        <section key={group} aria-label={t(`skills_group_${group}`, { agent })}>
          <h4 className={styles.group}>
            {t(`skills_group_${group}`, { agent })}
            <span className={styles.count}>{skills.length}</span>
          </h4>
          {skills.map((skill) => (
            <button
              key={skill.name}
              type="button"
              className={styles.skill}
              title={skill.description}
              onClick={() => use(skill)}
            >
              <span className={styles.command}>
                {sign}
                {skill.name}
              </span>
              <span className={styles.what}>{skill.description}</span>
            </button>
          ))}
        </section>
      ))}
    </SessionToolDialog>
  );
}
