import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getAppSetting, setAppSetting } from "../../../services/tauri";
import { SettingRow } from "../SettingRow";
import { defaultOf, isKeyModified } from "../registry";
import styles from "../Settings.module.css";

// Mirrors src/snapshot.rs DEFAULT_CHECKPOINT_RETENTION_COUNT and bounds.
// Out-of-range values are silently clamped by the backend reader; we
// clamp here too so the UI can't display a misleading value.
const DEFAULT_RETENTION = Number(defaultOf("checkpoint_retention_count"));
const MIN_RETENTION = 1;
const MAX_RETENTION = 1000;

// Backend (`read_checkpoint_retention_count` in src/chat.rs) parses the
// stored value as `usize` via `str::parse`, which accepts strings matching
// `^[0-9]+$` — no leading sign, no decimals, no whitespace, no scientific
// notation. The UI must match that contract exactly, otherwise
// `Number("1e2") = 100` or `Number(" 60") = 60` would display values the
// Rust side silently rejects (falling back to the default).
//
// Module-scope (rather than nested in the component) so its identity is
// stable across renders and it can be referenced from hooks without
// showing up in dependency arrays.
const STRICT_USIZE_RE = /^[0-9]+$/;
function parseStrictInteger(raw: string): number | null {
  if (!STRICT_USIZE_RE.test(raw)) return null;
  const n = Number(raw);
  return Number.isSafeInteger(n) ? n : null;
}

export function CheckpointRetentionSetting() {
  const { t } = useTranslation("settings");
  const { t: tCommon } = useTranslation("common");
  // Checkpoint retention: per-workspace cap on how many recent
  // checkpoints retain their file-restore snapshot. Older checkpoints
  // keep their chat history but lose the "restore files" affordance.
  const [retention, setRetention] = useState<number>(DEFAULT_RETENTION);
  const [retentionDraft, setRetentionDraft] = useState<string>(
    String(DEFAULT_RETENTION),
  );
  const [retentionSaving, setRetentionSaving] = useState(false);
  const [retentionError, setRetentionError] = useState<string | null>(null);

  useEffect(() => {
    getAppSetting("checkpoint_retention_count")
      .then((v) => {
        const n = v == null ? null : parseStrictInteger(v);
        const value =
          n == null
            ? DEFAULT_RETENTION
            : Math.min(MAX_RETENTION, Math.max(MIN_RETENTION, n));
        setRetention(value);
        setRetentionDraft(String(value));
      })
      .catch(() => {});
  }, []);

  const saveRetention = useCallback(async (draftOverride?: string) => {
    const parsed = parseStrictInteger(draftOverride ?? retentionDraft);
    if (parsed === null) {
      setRetentionError(t("checkpoint_retention_invalid"));
      return;
    }
    const clamped = Math.min(MAX_RETENTION, Math.max(MIN_RETENTION, parsed));
    setRetentionSaving(true);
    setRetentionError(null);
    try {
      await setAppSetting("checkpoint_retention_count", String(clamped));
      setRetention(clamped);
      setRetentionDraft(String(clamped));
    } catch (e) {
      setRetentionError(String(e));
    } finally {
      setRetentionSaving(false);
    }
  }, [retentionDraft, t]);

  return (
    <SettingRow
      id="checkpoint-retention"
      label={t("checkpoint_retention_title")}
      description={
        <>
          {t("checkpoint_retention_description", { count: retention })}
          {retentionError && (
            <div className={styles.error} role="alert">
              {retentionError}
            </div>
          )}
        </>
      }
      modified={isKeyModified("checkpoint_retention_count", String(retention))}
      onReset={() => {
        const dflt = defaultOf("checkpoint_retention_count");
        setRetentionDraft(dflt);
        void saveRetention(dflt);
      }}
    >
      <div className={styles.storageHeaderActions}>
        <input
          type="number"
          className={styles.numberInput}
          min={MIN_RETENTION}
          max={MAX_RETENTION}
          step={1}
          value={retentionDraft}
          disabled={retentionSaving}
          onChange={(e) => setRetentionDraft(e.target.value)}
          aria-label={t("checkpoint_retention_title")}
        />
        <button
          type="button"
          className={styles.iconBtn}
          onClick={() => void saveRetention()}
          disabled={
            retentionSaving ||
            retentionDraft === String(retention) ||
            parseStrictInteger(retentionDraft) === null
          }
        >
          {retentionSaving
            ? t("checkpoint_retention_saving")
            : tCommon("save")}
        </button>
      </div>
    </SettingRow>
  );
}
