import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type Ref,
} from "react";
import { useTranslation } from "react-i18next";
import { useWindowedRows } from "../../hooks/useWindowedRows";
import { selectClaudeSession } from "../../stores/slices/claudeSessionsSlice";
import { NEW_ACTIVITY_VIEW } from "../../stores/slices/claudeTeamSlice";
import { useAppStore } from "../../stores/useAppStore";
import type { Activity } from "../../types/claudeActivity";
import { formatTime } from "../scheduler/calendarFormat";
import { MachineChip } from "../machines/MachineChip";
import { Button, Icon, LoadingLabel, SegmentedControl, Surface, Switch } from "../ui";
import {
  askedNames,
  hasPlace,
  personKey,
  rowsByDay,
  wantedEntries,
  type ActivityRowData,
} from "./activityLog";
import { ActivityRow } from "./ActivityRow";
import { activityName, activityVerb } from "./activityWords";
import { showClaudePlace } from "./useClaudePlace";
import { useActivity } from "./useActivity";
import { useKeptPlace } from "./useKeptPlace";
import styles from "./ActivityPanel.module.css";

/** Load older entries this many pixels before the end is reached. */
const NEAR_END = 240;
const ROW_ESTIMATE = 72;
const NOTHING: Activity[] = [];
const FILTERS = ["all", "messages", "decisions"] as const;

/** The paired machine a session runs on. Its row says so also while the session
 *  itself is not loaded. */
function useConnectionOf(sessionId: string): string | null {
  return useAppStore((s) => {
    const loaded = selectClaudeSession(sessionId)(s)?.connectionId;
    if (loaded) return loaded;
    const home = Object.entries(s.sessionsByWorkspace).find(([, sessions]) =>
      sessions.some((c) => c.id === sessionId),
    )?.[0];
    return s.workspaces.find((ws) => ws.id === home)?.remote_connection_id ?? null;
  });
}

export interface ActivityPanelProps {
  id: string;
  sessionId: string;
  /** Changes whenever somebody sent something. */
  latest: number | null;
  /** The person just asked for it, so it takes the keyboard. */
  takeFocus: boolean;
  onClose: () => void;
}

/** Who did what in a session, and when, the newest first: nothing in here can
 *  be changed. Lies
 *  over its right side, above the last lines: it stays usable. */
export function ActivityPanel({ id, sessionId, latest, takeFocus, onClose }: ActivityPanelProps) {
  const { t } = useTranslation(["panel", "chat", "common"]);
  const chatSession = useAppStore((s) =>
    Object.values(s.sessionsByWorkspace)
      .flat()
      .find((c) => c.id === sessionId),
  );
  const hasChildren = useAppStore((s) =>
    Object.values(s.sessionsByWorkspace).some((all) => all.some((c) => c.parent_session_id === sessionId)),
  );
  const isLead = chatSession?.is_lead === true || hasChildren;
  // Closing the panel to look at the chat keeps the search.
  const view = useAppStore((s) => s.claudeActivityViews[sessionId]) ?? NEW_ACTIVITY_VIEW;
  const change = (part: Partial<typeof view>) =>
    useAppStore.getState().updateActivityView(sessionId, part);
  const { query, filter, person } = view;
  const withChildren = view.withChildren ?? isLead;
  const { log, problem, loadingOlder, loadOlder, retry, onlyMessages } = useActivity(
    sessionId,
    withChildren,
    latest,
  );
  const connectionId = useConnectionOf(sessionId);
  const panelRef = useRef<HTMLElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const switchId = useId();

  useEffect(() => {
    if (takeFocus) searchRef.current?.focus();
  }, [takeFocus]);
  // Without the search field, Escape still has to reach the panel.
  const unavailable = problem === "old-peer";
  useEffect(() => {
    if (takeFocus && unavailable) panelRef.current?.focus();
  }, [takeFocus, unavailable]);

  const entries = log?.entries ?? NOTHING;
  const people = useMemo(() => {
    const names = new Map<string, string>();
    for (const entry of entries) names.set(personKey(entry), activityName(t, entry));
    // Who was only asked can be looked for too.
    const known = new Set([...names.keys()].map((key) => key.split("\n")[0]));
    for (const name of entries.flatMap(askedNames)) {
      if (!known.has(name)) names.set(`${name}\n`, name);
    }
    return [...names].sort((a, b) => a[1].localeCompare(b[1]));
  }, [entries, t]);
  const shown = useMemo(
    () =>
      wantedEntries(entries, { filter, person, query }, (entry) =>
        [
          activityName(t, entry),
          activityVerb(t, entry),
          withChildren && entry.session_name,
        ]
          .filter(Boolean)
          .join(" "),
      ),
    [entries, filter, person, query, withChildren, t],
  );
  const filtering = filter !== "all" || person !== null || query.trim() !== "";

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || e.nativeEvent.isComposing) return;
    // Not for the app, where Escape stops a running agent.
    e.preventDefault();
    e.stopPropagation();
    onClose();
  };

  return (
    <Surface
      level={3}
      ref={panelRef as Ref<HTMLElement>}
      id={id}
      tabIndex={-1}
      role="dialog"
      aria-label={t("chat:claude_history")}
      className={styles.panel}
      onKeyDown={handleKeyDown}
    >
      <div className={styles.head}>
        <h2 className={styles.title}>{t("chat:claude_history")}</h2>
        {connectionId && <MachineChip connectionId={connectionId} />}
        <Button
          variant="ghost"
          size="sm"
          icon={<Icon name="close" size={14} />}
          aria-label={t("common:close")}
          title={t("common:close")}
          className={styles.close}
          onClick={onClose}
        />
      </div>
      {!unavailable && (
        <div className={styles.controls}>
          <div className={styles.search}>
            <Icon name="search" size={14} className={styles.searchIcon} />
            <input
              ref={searchRef}
              type="search"
              className={styles.searchInput}
              value={query}
              placeholder={onlyMessages ? t("chat:claude_sent_search") : t("panel:activity_search")}
              aria-label={onlyMessages ? t("chat:claude_sent_search") : t("panel:activity_search")}
              onChange={(e) => change({ query: e.target.value })}
            />
          </div>
          <div className={styles.filters}>
            {!onlyMessages && (
              <SegmentedControl
                size="sm"
                aria-label={t("panel:activity_filter")}
                value={filter}
                onChange={(value) => change({ filter: value })}
                options={FILTERS.map((value) => ({ value, label: t(`panel:activity_${value}`) }))}
              />
            )}
            {(people.length > 1 || person !== null) && (
              <select
                className={styles.person}
                aria-label={t("panel:activity_person")}
                value={person ?? "*"}
                onChange={(e) =>
                  change({ person: e.target.value === "*" ? null : e.target.value })
                }
              >
                <option value="*">{t("panel:activity_everybody")}</option>
                {people.map(([key, name]) => (
                  <option key={key} value={key}>
                    {name}
                  </option>
                ))}
              </select>
            )}
          </div>
          {isLead && !onlyMessages && (
            <div className={styles.children}>
              <label htmlFor={switchId}>{t("panel:activity_children")}</label>
              <Switch id={switchId} checked={withChildren} onChange={(on) => change({ withChildren: on })} />
            </div>
          )}
        </div>
      )}
      <ActivityList
        // Another list has another place to stand.
        key={String(withChildren)}
        sessionId={sessionId}
        entries={shown}
        start={`${filter}\n${person}\n${query}`}
        several={withChildren}
        loadsOlder={!!log?.hasOlder && !problem}
        loadingOlder={loadingOlder}
        onOlder={loadOlder}
        onShow={onClose}
      >
        {!log && !problem && (
          <div className={styles.note}>
            <LoadingLabel />
          </div>
        )}
        {log && !problem && !log.hasOlder && shown.length === 0 && (
          <p className={styles.note}>
            {filtering
              ? t("chat:claude_sent_no_match")
              : onlyMessages
                ? t("chat:claude_sent_empty")
                : t("panel:activity_empty")}
          </p>
        )}
        {unavailable && <p className={styles.note}>{t("chat:claude_sent_old_peer")}</p>}
      </ActivityList>
      {problem === "failed" && (
        <div className={styles.failed} role="alert">
          <span>{t("chat:claude_sent_failed")}</span>
          <Button size="sm" onClick={retry}>
            {t("common:retry")}
          </Button>
        </div>
      )}
    </Surface>
  );
}

function useDateWords() {
  const { i18n } = useTranslation();
  const lang = i18n.language;
  return useMemo(() => {
    const year = new Date().getFullYear();
    const day = { weekday: "long", day: "numeric", month: "long" } as const;
    const near = new Intl.DateTimeFormat(lang, day);
    const far = new Intl.DateTimeFormat(lang, { ...day, year: "numeric" });
    const full = new Intl.DateTimeFormat(lang, { dateStyle: "full", timeStyle: "medium" });
    return {
      day: (ms: number) => (new Date(ms).getFullYear() === year ? near : far).format(ms),
      time: (ms: number) => formatTime(ms, lang),
      full: (ms: number) => full.format(ms),
    };
  }, [lang]);
}

interface ActivityListProps {
  sessionId: string;
  entries: readonly Activity[];
  start: string;
  /** Entries of more than one session. */
  several: boolean;
  loadsOlder: boolean;
  loadingOlder: boolean;
  onOlder: () => void;
  /** The chat goes to one of the entries, and this panel lies over it. */
  onShow: () => void;
  children: ReactNode;
}

const keyOfRow = (row: ActivityRowData) => row.key;

function ActivityList({
  sessionId,
  entries,
  start,
  several,
  loadsOlder,
  loadingOlder,
  onOlder,
  onShow,
  children,
}: ActivityListProps) {
  const { t } = useTranslation(["panel", "chat"]);
  const words = useDateWords();
  const scrollerRef = useRef<HTMLDivElement>(null);
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(() => new Set());
  const rows = useMemo(() => rowsByDay(entries), [entries]);
  useKeptPlace(scrollerRef, start);
  const list = useWindowedRows({
    items: rows,
    keyOf: keyOfRow,
    estimate: ROW_ESTIMATE,
    spaceAs: "li",
  });

  // Also when what was found so far doesn't fill the list.
  const loadNearEnd = useCallback(() => {
    const scroller = scrollerRef.current;
    if (!scroller || !loadsOlder || loadingOlder) return;
    if (scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < NEAR_END) onOlder();
  }, [loadsOlder, loadingOlder, onOlder]);
  useEffect(() => {
    const scroller = scrollerRef.current;
    if (scroller && scroller.clientHeight > 0) loadNearEnd();
  }, [loadNearEnd, rows]);

  const connectionId = useConnectionOf(sessionId);
  const machine = useAppStore((s) => s.remoteConnections.find((c) => c.id === connectionId)?.name);
  const hostPlace = machine ? t("panel:activity_at", { machine }) : t("panel:activity_here");

  const toggle = useCallback(
    (key: string) =>
      setExpanded((now) => {
        const next = new Set(now);
        if (!next.delete(key)) next.add(key);
        return next;
      }),
    [],
  );
  // The rows keep their identity when the pane renders again.
  const onShowRef = useRef(onShow);
  useEffect(() => {
    onShowRef.current = onShow;
  }, [onShow]);
  const show = useCallback((entry: Activity) => {
    const found = Object.entries(useAppStore.getState().sessionsByWorkspace).find(([, sessions]) =>
      sessions.some((s) => s.id === entry.chat_session_id),
    );
    if (!found) return;
    onShowRef.current();
    showClaudePlace(found[0], entry.chat_session_id, {
      promptId: entry.prompt_id,
      text: entry.text,
      atMs: entry.at_ms,
    });
  }, []);

  return (
    <div
      ref={scrollerRef}
      className={styles.scroller}
      tabIndex={0}
      role="group"
      aria-label={t("chat:claude_history")}
      onScroll={loadNearEnd}
    >
      <ol
        ref={list.ref as Ref<HTMLOListElement>}
        className={styles.rows}
        onFocus={list.onFocus}
        role="list"
      >
        {list.children((row) =>
          row.type === "day" ? (
            <li key={row.key} className={styles.day}>
              <h3>{words.day(row.atMs)}</h3>
            </li>
          ) : (
            <ActivityRow
              key={row.key}
              entry={row.entry}
              time={words.time(row.entry.at_ms)}
              fullTime={words.full(row.entry.at_ms)}
              hostPlace={hostPlace}
              session={several ? row.entry.session_name : null}
              expanded={expanded.has(row.key)}
              onToggle={toggle}
              onShow={hasPlace(row.entry) ? show : null}
            />
          ),
        )}
      </ol>
      {loadsOlder && (
        <div className={styles.older}>
          {loadingOlder ? (
            <LoadingLabel />
          ) : (
            <Button variant="ghost" size="sm" onClick={onOlder}>
              {t("chat:claude_sent_older")}
            </Button>
          )}
        </div>
      )}
      {children}
    </div>
  );
}
