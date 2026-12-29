import { useEffect, useId, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore, selectActiveSessionId } from "../../stores/useAppStore";
import {
  type ScheduledTask,
  createCronRoutine,
  listChatSessions,
  scheduleWakeup,
  updateScheduledRoutine,
} from "../../services/tauri";
import { findProviderQualifiedModel, type Model } from "../chat/modelRegistry";
import { useModelRegistry } from "../chat/useModelRegistry";
import { WhenField, localDateTime } from "../scheduler/WhenField";
import { DAILY_AT_NINE, cronFromRepeat, repeatFromCron, type Repeat } from "../scheduler/repeat";
import { TASK_TEMPLATES } from "../scheduler/templates";
import { groupSessions } from "../sessions/sessionGroup";
import { sessionNameIn } from "../sessions/sessionName";
import { SegmentedControl, Select } from "../ui";
import { AddRepoModal } from "./AddRepoModal";
import { Modal } from "./Modal";
import shared from "./shared.module.css";
import styles from "./CreateScheduledTaskModal.module.css";

type TaskType = "wakeup" | "cron";

/** Sentinel for the workspace dropdown's "create a fresh workspace each run"
 *  choice. Distinct from any real workspace id. */
const NEW_WORKSPACE = "__new_workspace__";

/** Sentinel for the session dropdown's "create a fresh session each run"
 *  choice. Distinct from any real session id. */
const NEW_SESSION = "__new_session__";

/** The choice in the project dropdown that opens the dialog for a new one. */
const ADD_PROJECT = "__add_project__";

/** Sentinel for the model dropdown's "use global default provider/model" choice. */
const DEFAULT_MODEL = "__default_model__";

function modelOptionValue(model: string, provider: string | null): string {
  return provider && provider !== "anthropic" ? `${provider}/${model}` : model;
}

function entryOptionValue(entry: Model): string {
  return modelOptionValue(entry.id, entry.providerId ?? null);
}

function groupModels(registry: readonly Model[]): [string, Model[]][] {
  const groups = new Map<string, Model[]>();
  for (const entry of registry) {
    const bucket = groups.get(entry.group);
    if (bucket) bucket.push(entry);
    else groups.set(entry.group, [entry]);
  }
  return [...groups.entries()];
}

/** Very-loose 5-field cron validator. The backend has the authoritative
 *  parser; this just catches obvious typos before the round trip. */
function looksLikeCron(expr: string): boolean {
  const trimmed = expr.trim();
  if (!trimmed) return false;
  return trimmed.split(/\s+/).length === 5;
}

export function CreateScheduledTaskModal() {
  const { t } = useTranslation("scheduler");
  const { t: tCommon } = useTranslation("common");
  const closeModal = useAppStore((s) => s.closeModal);
  const modalData = useAppStore((s) => s.modalData);
  const repositories = useAppStore((s) => s.repositories);
  const workspaces = useAppStore((s) => s.workspaces);
  const sessionsByWorkspace = useAppStore((s) => s.sessionsByWorkspace);
  const sessionsLoadedByWorkspace = useAppStore((s) => s.sessionsLoadedByWorkspace);
  const setSessionsForWorkspace = useAppStore((s) => s.setSessionsForWorkspace);
  const loadScheduledTasks = useAppStore((s) => s.loadScheduledTasks);
  const activeSessionId = useAppStore(selectActiveSessionId);
  const selectedWorkspaceId = useAppStore((s) => s.selectedWorkspaceId);
  const ids = useId();
  const disable1mContext = useAppStore((s) => s.disable1mContext);
  const fullRegistry = useModelRegistry();

  const editTask =
    modalData.editTask &&
    typeof modalData.editTask === "object" &&
    "id" in modalData.editTask
      ? (modalData.editTask as ScheduledTask)
      : null;

  const prefillSessionId =
    typeof modalData.sessionId === "string" ? (modalData.sessionId as string) : null;
  const prefillPrompt =
    editTask?.prompt ??
    (typeof modalData.prompt === "string" ? (modalData.prompt as string) : "");
  const prefillFireAt =
    editTask?.fire_at ??
    (typeof modalData.fireAt === "string" ? (modalData.fireAt as string) : null);
  const prefillCron =
    editTask?.cron_expr ??
    (typeof modalData.cronExpr === "string" ? (modalData.cronExpr as string) : "");
  const prefillMode =
    editTask?.kind ??
    (modalData.mode === "cron" || modalData.mode === "wakeup"
      ? (modalData.mode as TaskType)
      : null);

  // Active (non-archived) workspaces for a repo, in sidebar order.
  const workspacesForRepo = (repoId: string) =>
    workspaces
      .filter((w) => w.repository_id === repoId && w.status !== "Archived")
      .sort((a, b) => a.sort_order - b.sort_order);

  // Resolve the initial repo/workspace once, at mount, from the task being
  // edited, then the prefilled session (a `/schedule` from a chat), then the
  // currently open workspace, then the first available workspace.
  const [repoId, setRepoId] = useState<string>(() => {
    if (editTask) return editTask.repository_id;
    const s = useAppStore.getState();
    const seedWsId =
      (prefillSessionId &&
        Object.entries(s.sessionsByWorkspace).find(([, list]) =>
          list.some((cs) => cs.id === prefillSessionId),
        )?.[0]) ||
      s.selectedWorkspaceId ||
      s.workspaces.find((w) => w.status !== "Archived")?.id ||
      "";
    return s.workspaces.find((w) => w.id === seedWsId)?.repository_id ?? s.repositories[0]?.id ?? "";
  });
  const [workspaceId, setWorkspaceId] = useState<string>(() => {
    if (editTask) {
      return editTask.create_new_workspace
        ? NEW_WORKSPACE
        : (editTask.workspace_id ?? NEW_WORKSPACE);
    }
    const s = useAppStore.getState();
    if (prefillSessionId) {
      const hit = Object.entries(s.sessionsByWorkspace).find(([, list]) =>
        list.some((cs) => cs.id === prefillSessionId),
      );
      if (hit) return hit[0];
    }
    return (
      s.selectedWorkspaceId ||
      s.workspaces.find((w) => w.status !== "Archived")?.id ||
      NEW_WORKSPACE
    );
  });
  const [sessionTarget, setSessionTarget] = useState<string>(() => {
    if (editTask) {
      return editTask.create_new_workspace || editTask.create_new_session
        ? NEW_SESSION
        : (editTask.chat_session_id ?? NEW_SESSION);
    }
    return prefillSessionId ?? activeSessionId ?? NEW_SESSION;
  });
  const [selectedModel, setSelectedModel] = useState<string | null>(
    () => editTask?.model ?? null,
  );
  const [selectedBackendId, setSelectedBackendId] = useState<string | null>(
    () => editTask?.backend_id ?? null,
  );

  const [type, setType] = useState<TaskType>(
    () => prefillMode ?? (prefillCron ? "cron" : "wakeup"),
  );
  const [fireAt, setFireAt] = useState<string>(() => {
    if (prefillFireAt) {
      const d = new Date(prefillFireAt);
      if (!Number.isNaN(d.getTime())) return localDateTime(d);
    }
    return localDateTime(new Date(Date.now() + 60 * 60 * 1000));
  });
  const [repeat, setRepeat] = useState<Repeat>(() => {
    if (!prefillCron) return DAILY_AT_NINE;
    const known = repeatFromCron(prefillCron);
    // Only the expression by hand can also stand for one run.
    return editTask?.recurring === false ? { ...known, kind: "custom", expr: prefillCron } : known;
  });
  const [name, setName] = useState<string>(() => editTask?.name ?? "");
  const [recurring, setRecurring] = useState<boolean>(() =>
    editTask && editTask.kind === "cron" ? editTask.recurring : true,
  );
  const [prompt, setPrompt] = useState<string>(prefillPrompt);
  /** Goes away with the first change to its prompt. */
  const template = TASK_TEMPLATES.find(({ id }) => prompt === t(`template_${id}_prompt`));
  const pickTemplate = (id: string) => {
    const picked = TASK_TEMPLATES.find((one) => one.id === id);
    if (!picked) return;
    setPrompt(t(`template_${picked.id}_prompt`));
    setName(t(`template_${picked.id}_title`));
    setType("cron");
    setRepeat(picked.repeat);
    // So that what one run says doesn't fill the next one's memory.
    setSessionTarget(NEW_SESSION);
  };
  const askedFor = editTask ? undefined : modalData.template;
  useEffect(() => {
    if (typeof askedFor === "string") pickTemplate(askedFor);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [askedFor]);
  const [loadingSessions, setLoadingSessions] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const modelRegistry = useMemo(
    () =>
      disable1mContext
        ? fullRegistry.filter((m) => m.contextWindowTokens < 1_000_000)
        : fullRegistry,
    [fullRegistry, disable1mContext],
  );
  const groupedModels = useMemo(() => groupModels(modelRegistry), [modelRegistry]);
  const matchedModel = useMemo(
    () => findProviderQualifiedModel(modelRegistry, selectedModel, selectedBackendId),
    [modelRegistry, selectedModel, selectedBackendId],
  );
  const staleModelValue =
    selectedModel && !matchedModel
      ? modelOptionValue(selectedModel, selectedBackendId)
      : null;
  const modelSelectValue =
    staleModelValue ?? (matchedModel ? entryOptionValue(matchedModel) : DEFAULT_MODEL);

  const handleModelChange = (value: string) => {
    if (value === DEFAULT_MODEL) {
      setSelectedModel(null);
      setSelectedBackendId(null);
      return;
    }
    const entry = modelRegistry.find((m) => entryOptionValue(m) === value);
    if (entry) {
      setSelectedModel(entry.id);
      setSelectedBackendId(entry.providerId ?? "anthropic");
      return;
    }
    if (selectedModel && value === modelOptionValue(selectedModel, selectedBackendId)) {
      return;
    }
    setSelectedModel(null);
    setSelectedBackendId(null);
  };

  const usesNewWorkspace = workspaceId === NEW_WORKSPACE;

  // Lazy-load the chosen workspace's sessions. SessionTabs only loads the
  // open workspace, so unopened ones are blank until we fetch them here.
  useEffect(() => {
    if (!workspaceId || usesNewWorkspace || sessionsLoadedByWorkspace[workspaceId]) return;
    let cancelled = false;
    setLoadingSessions(true);
    listChatSessions(workspaceId)
      .then((list) => {
        if (!cancelled) setSessionsForWorkspace(workspaceId, list);
      })
      .catch(() => {
        // Nothing to go on in; a new session still works.
        if (!cancelled) setSessionTarget((prev) => prev || NEW_SESSION);
      })
      .finally(() => {
        if (!cancelled) setLoadingSessions(false);
      });
    return () => {
      cancelled = true;
    };
  }, [workspaceId, usesNewWorkspace, sessionsLoadedByWorkspace, setSessionsForWorkspace]);

  // Keep the workspace consistent with the selected repo, while preserving an
  // explicit "new workspace each run" choice across repo switches.
  useEffect(() => {
    if (workspaceId === NEW_WORKSPACE) return;
    const list = workspacesForRepo(repoId);
    if (workspaceId && list.some((w) => w.id === workspaceId)) return;
    setWorkspaceId(list[0]?.id ?? NEW_WORKSPACE);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [repoId]);

  const workspaceSessions = useMemo(
    () =>
      usesNewWorkspace
        ? []
        : (sessionsByWorkspace[workspaceId] ?? []).filter((s) => s.status !== "Archived"),
    [sessionsByWorkspace, workspaceId, usesNewWorkspace],
  );

  /** What "this session" is: the one that the sidebar calls by its name. */
  const mainSessionId =
    (groupSessions(workspaceSessions).main ?? workspaceSessions[0])?.id ?? NEW_SESSION;

  // Once the workspace's sessions are known, drop a stale session target
  // (one belonging to a different workspace) down to the first session, or
  // to "new session" if the workspace has none. Never clobbers an explicit
  // "new session" choice.
  useEffect(() => {
    if (!workspaceId || usesNewWorkspace || !sessionsLoadedByWorkspace[workspaceId]) return;
    setSessionTarget((prev) => {
      if (prev === NEW_SESSION) return prev;
      if (workspaceSessions.some((s) => s.id === prev)) return prev;
      return mainSessionId;
    });
  }, [workspaceId, usesNewWorkspace, workspaceSessions, mainSessionId, sessionsLoadedByWorkspace]);

  const repoWorkspaces = workspacesForRepo(repoId);
  const [addsProject, setAddsProject] = useState(false);
  const usesNewSession = usesNewWorkspace || sessionTarget === NEW_SESSION;
  const names = { workspaces, sessionsByWorkspace };
  // Whoever picks a session by its name means that one.
  const pickWorkspace = (id: string) => {
    setWorkspaceId(id);
    if (id !== NEW_WORKSPACE) setSessionTarget("");
  };
  const canSubmit =
    !submitting &&
    (usesNewWorkspace ? !!repoId : !!workspaceId && (usesNewSession || !!sessionTarget));

  const handleSubmit = async () => {
    setError(null);
    if (usesNewWorkspace) {
      if (!repoId) {
        setError(t("error_pick_repo"));
        return;
      }
    } else {
      if (!workspaceId) {
        setError(t("error_pick_workspace"));
        return;
      }
      if (!usesNewSession && !sessionTarget) {
        setError(t("error_pick_session"));
        return;
      }
    }
    if (!prompt.trim()) {
      setError(t("error_empty_prompt"));
      return;
    }
    const targetArgs = usesNewWorkspace
      ? { repositoryId: repoId, createNewWorkspace: true }
      : usesNewSession
        ? { workspaceId, createNewSession: true }
        : { sessionId: sessionTarget };
    const modelArgs = {
      backendId: selectedBackendId ?? undefined,
      model: selectedModel ?? undefined,
    };
    try {
      setSubmitting(true);
      if (type === "wakeup") {
        const when = new Date(fireAt);
        if (Number.isNaN(when.getTime())) {
          setError(t("error_bad_time"));
          setSubmitting(false);
          return;
        }
        if (editTask) {
          await updateScheduledRoutine({
            id: editTask.id,
            kind: "wakeup",
            ...targetArgs,
            ...modelArgs,
            fireAt: when.toISOString(),
            prompt: prompt.trim(),
            recurring: false,
          });
        } else {
          await scheduleWakeup({
            ...targetArgs,
            ...modelArgs,
            fireAt: when.toISOString(),
            prompt: prompt.trim(),
          });
        }
      } else {
        const cronExpr = cronFromRepeat(repeat);
        const again = repeat.kind !== "custom" || recurring;
        if (!looksLikeCron(cronExpr)) {
          setError(t("error_bad_cron"));
          setSubmitting(false);
          return;
        }
        if (editTask) {
          await updateScheduledRoutine({
            id: editTask.id,
            kind: "cron",
            ...targetArgs,
            ...modelArgs,
            name: name.trim() || undefined,
            cronExpr,
            prompt: prompt.trim(),
            recurring: again,
          });
        } else {
          await createCronRoutine({
            ...targetArgs,
            ...modelArgs,
            name: name.trim() || undefined,
            cronExpr,
            prompt: prompt.trim(),
            recurring: again,
          });
        }
      }
      void loadScheduledTasks();
      closeModal();
    } catch (e) {
      setError(String(e));
    } finally {
      setSubmitting(false);
    }
  };

  const chatName = workspaceSessions.find((s) => s.id === sessionTarget)?.name ?? "";

  return (
    <>
      <Modal title={editTask ? t("modal_edit_title") : t("modal_title")} onClose={closeModal} wide>
        <div className={shared.field}>
          <label className={shared.label} htmlFor={`${ids}-prompt`}>{t("prompt_label")}</label>
          <textarea
            id={`${ids}-prompt`}
            className={shared.input}
            rows={4}
            autoFocus
            value={prompt}
            onChange={(e) => setPrompt(e.target.value)}
            placeholder={t("prompt_placeholder")}
          />
          <div className={styles.below}>
            {/* Not over a prompt that somebody wrote. */}
            {(!prompt.trim() || template) && !editTask ? (
              <Select
                quiet={template ? t(`template_${template.id}_title`) : t("template_pick")}
                aria-label={t("templates_label")}
                value={template?.id ?? ""}
                onChange={(e) => pickTemplate(e.target.value)}
              >
                <option value="" disabled>{t("template_pick")}</option>
                {TASK_TEMPLATES.map(({ id }) => (
                  <option key={id} value={id}>{t(`template_${id}_title`)}</option>
                ))}
              </Select>
            ) : (
              <span />
            )}
            <Select
              quiet={
                matchedModel?.label ??
                (selectedModel ? t("model_unavailable_option", { model: selectedModel }) : t("model_default_option"))
              }
              aria-label={t("model_label")}
              title={
                !selectedModel
                  ? t("model_default_hint")
                  : staleModelValue
                    ? t("model_unavailable_hint")
                    : t("model_pinned_hint")
              }
              value={modelSelectValue}
              onChange={(e) => handleModelChange(e.target.value)}
            >
              <option value={DEFAULT_MODEL}>{t("model_default_option")}</option>
              {staleModelValue && selectedModel && (
                <option value={staleModelValue}>
                  {t("model_unavailable_option", { model: selectedModel })}
                </option>
              )}
              {groupedModels.map(([group, models]) => (
                <optgroup key={group} label={group}>
                  {models.map((entry) => (
                    <option key={entryOptionValue(entry)} value={entryOptionValue(entry)}>
                      {entry.label}
                    </option>
                  ))}
                </optgroup>
              ))}
            </Select>
          </div>
          {staleModelValue && <div className={shared.smallHint}>{t("model_unavailable_hint")}</div>}
        </div>

        <WhenField
          repeats={type === "cron"}
          onRepeatsChange={(repeats) => setType(repeats ? "cron" : "wakeup")}
          at={fireAt}
          onAtChange={setFireAt}
          repeat={repeat}
          onRepeatChange={setRepeat}
        />
        {type === "cron" && repeat.kind === "custom" && (
          <label className={`${shared.checkboxRow} ${shared.field}`}>
            <input
              type="checkbox"
              checked={recurring}
              onChange={(e) => setRecurring(e.target.checked)}
            />
            <span>{t("recurring_label")}</span>
          </label>
        )}

        <div className={styles.pair}>
          <div className={shared.field}>
            <label className={shared.label} htmlFor={`${ids}-project`}>{t("target_repo")}</label>
            <Select
              id={`${ids}-project`}
              value={repoId}
              onChange={(e) => {
                if (e.target.value === ADD_PROJECT) setAddsProject(true);
                else setRepoId(e.target.value);
              }}
            >
              {repositories.length === 0 && (
                <option value="" disabled>{t("no_repos")}</option>
              )}
              {repositories.map((r) => (
                <option key={r.id} value={r.id}>
                  {r.name}
                </option>
              ))}
              <hr />
              <option value={ADD_PROJECT}>{t("add_project_option")}</option>
            </Select>
          </div>
          <div className={shared.field}>
            <label className={shared.label} htmlFor={`${ids}-session`}>{t("target_workspace")}</label>
            <Select
              id={`${ids}-session`}
              value={workspaceId}
              onChange={(e) => pickWorkspace(e.target.value)}
              disabled={!repoId}
            >
              <option value={NEW_WORKSPACE}>{t("new_workspace_option")}</option>
              {repoWorkspaces.map((w) => (
                <option key={w.id} value={w.id}>
                  {w.id === selectedWorkspaceId
                    ? `${sessionNameIn(names, w.id, null)} (${t("session_current")})`
                    : sessionNameIn(names, w.id, null)}
                </option>
              ))}
            </Select>
          </div>
        </div>

        <div className={shared.field}>
          {!usesNewWorkspace && (
            <div className={styles.target}>
              <SegmentedControl
                aria-label={t("each_run_label")}
                value={usesNewSession ? "new" : "same"}
                onChange={(value) => setSessionTarget(value === "new" ? NEW_SESSION : mainSessionId)}
                options={[
                  { value: "same", label: t("each_run_same"), disabled: workspaceSessions.length === 0 },
                  { value: "new", label: t("each_run_new") },
                ]}
              />
              {!usesNewSession && workspaceSessions.length > 1 && (
                <Select
                  className={styles.chat}
                  quiet={t("session_chat", { name: chatName })}
                  aria-label={t("session_label")}
                  value={sessionTarget}
                  onChange={(e) => setSessionTarget(e.target.value)}
                >
                  {workspaceSessions.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.id === activeSessionId ? `${s.name} (${t("session_current")})` : s.name}
                    </option>
                  ))}
                </Select>
              )}
            </div>
          )}
          {(usesNewSession || loadingSessions) && (
            <div className={shared.smallHint}>
              {usesNewWorkspace
                ? t("new_workspace_hint")
                : loadingSessions
                  ? t("loading_sessions")
                  : t("new_session_hint")}
            </div>
          )}
        </div>

        {type === "cron" && (
          <div className={shared.field}>
            <label className={shared.label} htmlFor={`${ids}-name`}>{t("name_label")}</label>
            <input
              id={`${ids}-name`}
              className={shared.input}
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
          </div>
        )}

        {error && <div className={shared.error}>{error}</div>}

        <div className={shared.actions}>
          <button className={shared.btn} onClick={closeModal}>
            {tCommon("cancel")}
          </button>
          <button className={shared.btnPrimary} onClick={handleSubmit} disabled={!canSubmit}>
            {editTask
              ? submitting
                ? t("saving")
                : t("save_btn")
              : submitting
                ? t("creating")
                : t("create_btn")}
          </button>
        </div>
      </Modal>
      {addsProject && (
        <AddRepoModal
          onClose={() => setAddsProject(false)}
          onAdded={(id) => {
            setAddsProject(false);
            setRepoId(id);
          }}
        />
      )}
    </>
  );
}
