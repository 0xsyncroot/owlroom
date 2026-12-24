import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getAppSetting, setAppSetting } from "../../../services/tauri";
import { isEffortSupported, isFastSupported } from "../../chat/modelCapabilities";
import {
  getReasoningLevels,
  normalizeReasoningLevel,
  reasoningVariantForModel,
} from "../../chat/reasoningControls";
import { useModelRegistry } from "../../chat/useModelRegistry";
import { SettingRow, SettingToggle } from "../SettingRow";
import { normalizeBackendId } from "../codexBackendMigration";
import { defaultBool, defaultOf, isKeyModified } from "../registry";
import styles from "../Settings.module.css";

/**
 * How a new chat with an agent other than Claude starts. The levels follow the
 * default model (Agents and providers), which the same chats start on.
 */
export function OtherAgentDefaults() {
  const { t } = useTranslation("settings");
  const registry = useModelRegistry();
  const [defaultBackend, setDefaultBackend] = useState(defaultOf("default_agent_backend"));
  const [defaultModel, setDefaultModel] = useState(defaultOf("default_model"));
  const [effort, setEffort] = useState(defaultOf("default_effort"));
  const [showThinking, setShowThinking] = useState(defaultBool("default_show_thinking"));
  const [planMode, setPlanMode] = useState(defaultBool("default_plan_mode"));
  const [fastMode, setFastMode] = useState(defaultBool("default_fast_mode"));
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    getAppSetting("default_model")
      .then((val) => {
        if (val) setDefaultModel(val);
      })
      .catch(() => {});
    getAppSetting("default_agent_backend")
      .then((val) => {
        if (val) setDefaultBackend(normalizeBackendId(val));
      })
      .catch(() => {});
    getAppSetting("default_effort")
      .then((val) => {
        if (val) setEffort(val);
      })
      .catch(() => {});
    getAppSetting("default_show_thinking")
      .then((val) => setShowThinking(val === "true"))
      .catch(() => {});
    getAppSetting("default_plan_mode")
      .then((val) => setPlanMode(val === "true"))
      .catch(() => {});
    getAppSetting("default_fast_mode")
      .then((val) => setFastMode(val === "true"))
      .catch(() => {});
  }, []);

  const save = async <T,>(key: string, set: (v: T) => void, next: T, previous: T) => {
    set(next);
    try {
      setError(null);
      await setAppSetting(key, String(next));
    } catch (e) {
      set(previous);
      setError(String(e));
    }
  };

  const model = registry.find(
    (m) => (m.providerId ?? "anthropic") === defaultBackend && m.id === defaultModel,
  );
  const variant = reasoningVariantForModel(model);
  const isCodex = variant === "codex";
  const effortDisabled = !(model?.supportsEffort ?? isEffortSupported(defaultModel));
  const fastDisabled = !(model?.supportsFastMode ?? isFastSupported(defaultModel));
  const effortLabel = isCodex
    ? t("models_default_codex_reasoning_effort")
    : t("models_default_effort");
  const showThinkingLabel = isCodex ? t("models_show_codex_reasoning") : t("models_show_thinking");

  return (
    <>
      {error && (
        <div className={styles.error} role="alert">
          {error}
        </div>
      )}

      <SettingRow
        id="default-effort"
        label={effortLabel}
        description={
          <>
            {isCodex
              ? t("models_default_codex_reasoning_effort_desc")
              : t("models_default_effort_desc")}
            {effortDisabled && t("models_effort_not_supported")}
          </>
        }
        modified={isKeyModified("default_effort", effort)}
        onReset={() => void save("default_effort", setEffort, defaultOf("default_effort"), effort)}
      >
        <select
          className={`${styles.select}${effortDisabled ? ` ${styles.selectDim}` : ""}`}
          value={normalizeReasoningLevel(effort, defaultModel, variant)}
          aria-label={effortLabel}
          onChange={(e) => void save("default_effort", setEffort, e.target.value, effort)}
          disabled={effortDisabled}
        >
          {getReasoningLevels(defaultModel, variant).map((l) => (
            <option key={l.id} value={l.id}>
              {l.label}
            </option>
          ))}
        </select>
      </SettingRow>

      <SettingRow
        id="default-show-thinking"
        label={showThinkingLabel}
        description={isCodex ? t("models_show_codex_reasoning_desc") : t("models_show_thinking_desc")}
        modified={isKeyModified("default_show_thinking", String(showThinking))}
        onReset={() => void save("default_show_thinking", setShowThinking, false, showThinking)}
      >
        <SettingToggle
          checked={showThinking}
          label={showThinkingLabel}
          onChange={(next) => void save("default_show_thinking", setShowThinking, next, showThinking)}
        />
      </SettingRow>

      <SettingRow
        id="default-plan-mode"
        label={t("models_default_plan_mode")}
        description={t("models_default_plan_mode_desc")}
        modified={isKeyModified("default_plan_mode", String(planMode))}
        onReset={() => void save("default_plan_mode", setPlanMode, false, planMode)}
      >
        <SettingToggle
          checked={planMode}
          label={t("models_default_plan_mode")}
          onChange={(next) => void save("default_plan_mode", setPlanMode, next, planMode)}
        />
      </SettingRow>

      <SettingRow
        id="default-fast-mode"
        label={t("models_default_fast_mode")}
        description={
          <>
            {t("models_default_fast_mode_desc")}
            {fastDisabled && t("models_fast_not_supported")}
          </>
        }
        modified={isKeyModified("default_fast_mode", String(fastMode))}
        onReset={() => void save("default_fast_mode", setFastMode, false, fastMode)}
      >
        <SettingToggle
          checked={fastMode && !fastDisabled}
          label={t("models_default_fast_mode")}
          disabled={fastDisabled}
          onChange={(next) => void save("default_fast_mode", setFastMode, next, fastMode)}
        />
      </SettingRow>
    </>
  );
}
