import { useState, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { sessionNameIn } from "../sessions/sessionName";
import styles from "./FuzzyFinder.module.css";

export function FuzzyFinder() {
  const { t } = useTranslation();
  const workspaces = useAppStore((s) => s.workspaces);
  const repositories = useAppStore((s) => s.repositories);
  const selectWorkspace = useAppStore((s) => s.selectWorkspace);
  const toggleFuzzyFinder = useAppStore((s) => s.toggleFuzzyFinder);
  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);

  const sessionsByWorkspace = useAppStore((s) => s.sessionsByWorkspace);
  const names = useMemo(
    () =>
      Object.fromEntries(
        workspaces.map((ws) => [ws.id, sessionNameIn({ workspaces, sessionsByWorkspace }, ws.id, null)]),
      ),
    [workspaces, sessionsByWorkspace],
  );
  const results = useMemo(() => {
    const q = query.toLowerCase();
    return workspaces.filter(
      (ws) =>
        names[ws.id].toLowerCase().includes(q) ||
        ws.name.toLowerCase().includes(q) ||
        ws.branch_name.toLowerCase().includes(q)
    );
  }, [workspaces, names, query]);

  const handleSelect = (wsId: string) => {
    selectWorkspace(wsId);
    toggleFuzzyFinder();
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setSelectedIndex((i) => Math.min(i + 1, results.length - 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setSelectedIndex((i) => Math.max(i - 1, 0));
    } else if (e.key === "Enter" && results[selectedIndex]) {
      handleSelect(results[selectedIndex].id);
    } else if (e.key === "Escape") {
      // Stop the native event so the global dismiss-or-stop handler in
      // useKeyboardShortcuts doesn't also fire with a stale `fuzzyFinderOpen`
      // closure and fall through to stopping the running agent.
      e.preventDefault();
      e.nativeEvent.stopImmediatePropagation();
      toggleFuzzyFinder();
    }
  };

  return (
    <div className={styles.backdrop} onClick={toggleFuzzyFinder}>
      <div className={styles.card} onClick={(e) => e.stopPropagation()}>
        <input
          className={styles.input}
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setSelectedIndex(0);
          }}
          onKeyDown={handleKeyDown}
          placeholder={t("fuzzy_placeholder")}
          autoFocus
        />
        <div className={styles.results}>
          {results.length === 0 ? (
            <div className={styles.empty}>{t("fuzzy_empty")}</div>
          ) : (
            results.map((ws, i) => {
              const repo = repositories.find(
                (r) => r.id === ws.repository_id
              );
              return (
                <div
                  key={ws.id}
                  className={`${styles.result} ${i === selectedIndex ? styles.resultSelected : ""}`}
                  onClick={() => handleSelect(ws.id)}
                  onMouseEnter={() => setSelectedIndex(i)}
                >
                  <div className={styles.resultName}>{names[ws.id]}</div>
                  <div className={styles.resultMeta}>
                    {[repo?.name, ws.branch_name].filter(Boolean).join(" · ")}
                  </div>
                </div>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
}
