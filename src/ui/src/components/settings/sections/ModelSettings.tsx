import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import i18n from "../../../i18n";
import {
  deleteAgentBackend,
  deleteAppSetting,
  getAppSetting,
  launchAntigravityLogin,
  launchCodexLogin,
  listAgentBackends,
  listAppSettingsWithPrefix,
  refreshAgentBackendModels,
  resetAgentSession,
  saveAgentBackend,
  saveAgentBackendSecret,
  setAppSetting,
  testAgentBackend,
} from "../../../services/tauri";
import type { AgentBackendConfig } from "../../../services/tauri";
import { reasoningVariantForModel } from "../../chat/reasoningControls";
import { resolveModelSelection } from "../../chat/modelRegistry";
import { useModelRegistry } from "../../chat/useModelRegistry";
import { useAppStore } from "../../../stores/useAppStore";
import { formatBackendError } from "../backendSettingsErrors";
import { AcpBackendAddForm, parseAcpArgs } from "./AcpBackendAddForm";
import { ApiEndpointsCard, type EndpointHeading } from "./ApiEndpointsCard";
import { groupBackendCards, isAddedApiEndpoint } from "../apiEndpoints";
import {
  planAlternativeBackendDisableCleanup,
  type AlternativeBackendCleanupPlan,
} from "../alternativeBackendCleanup";
import {
  ANTIGRAVITY_BACKEND,
  planAntigravityGateDisable,
  visibleProviderBackends,
} from "../backendGates";
import { SearchableSelect } from "../SearchableSelect";
import { normalizeDefaultsForModel } from "../defaultModelNormalization";
import {
  NATIVE_CODEX_BACKEND,
  normalizeBackendId,
  planCodexBackendGateMigration,
  resolveCodexBackendMigrationModel,
} from "../codexBackendMigration";
import { shouldShowBackendTestButton } from "../agentBackendStartupRefresh";
import { BackendModelList } from "../BackendModelList";
import { EditableBackendName } from "../EditableBackendName";
import {
  DEFAULT_OPENAI_API_LABEL,
  OPENAI_API_BASE_URL,
  apiProtocolFromValue,
  apiProtocolValue,
  detectedApiProtocol,
  protocolIsSelectable,
  showsApiProtocol,
} from "../backendApiProtocol";
import { backendModelRows, supportsModelCuration } from "../backendModelSelection";
import { WorkspaceNamingModelField } from "../WorkspaceNamingModelField";
import {
  WORKSPACE_NAMING_MODEL_PREFIX,
  parseWorkspaceNamingModels,
  workspaceNamingModelKey,
} from "../workspaceNamingModel";
import { SectionTitle } from "../SettingsHeading";
import { SettingGroup, SettingRow, SettingToggle } from "../SettingRow";
import { defaultOf, isKeyModified } from "../registry";
import styles from "../Settings.module.css";

const BACKEND_AUTO_DETECT_DISABLED_PREFIX = "agent_backend_auto_detect_disabled:";

function autoDetectDisabledKey(backendId: string) {
  return `${BACKEND_AUTO_DETECT_DISABLED_PREFIX}${backendId}`;
}

/** The default agent and model for new chats, and every provider's card. */
export function ModelSettings() {
  const { t } = useTranslation("settings");
  const [defaultModel, setDefaultModel] = useState(defaultOf("default_model"));
  const [defaultBackend, setDefaultBackend] = useState(defaultOf("default_agent_backend"));
  const [namingModels, setNamingModels] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  // Tolerant-loader diagnostics: non-fatal warnings emitted when stored
  // backend entries have a `kind` this build doesn't recognize — i.e. a
  // newer build wrote them, or the user downgraded. The backend keeps
  // those entries as opaque passthrough, so the banner's job is only to
  // say they aren't active this session.
  // Kinds retired for good (`pi_sdk` / `lm_studio`) deliberately do NOT
  // land here: the loader drops them silently and purges them from
  // storage, because no future build will revive them.
  const [backendWarnings, setBackendWarnings] = useState<string[]>([]);
  const alternativeBackendsEnabled = useAppStore((s) => s.alternativeBackendsEnabled);
  const alternativeBackendsAvailable = useAppStore((s) => s.alternativeBackendsAvailable);
  const setAlternativeBackendsEnabled = useAppStore((s) => s.setAlternativeBackendsEnabled);
  const codexEnabled = useAppStore((s) => s.codexEnabled);
  const setCodexEnabled = useAppStore((s) => s.setCodexEnabled);
  const antigravityEnabled = useAppStore((s) => s.antigravityEnabled);
  const setAntigravityEnabled = useAppStore((s) => s.setAntigravityEnabled);
  const agentBackends = useAppStore((s) => s.agentBackends);
  const setAgentBackends = useAppStore((s) => s.setAgentBackends);
  const setDefaultAgentBackendId = useAppStore((s) => s.setDefaultAgentBackendId);

  useEffect(() => {
    getAppSetting("default_model")
      .then((val) => { if (val) setDefaultModel(val); })
      .catch(() => {});
    getAppSetting("default_agent_backend")
      .then((val) => {
        if (val) {
          const backendId = normalizeBackendId(val);
          setDefaultBackend(backendId);
          setDefaultAgentBackendId(backendId);
        }
      })
      .catch(() => {});
    listAgentBackends()
      .then((data) => {
        setAgentBackends(data.backends);
        setDefaultBackend(data.default_backend_id);
        setDefaultAgentBackendId(data.default_backend_id);
        setBackendWarnings(data.warnings ?? []);
      })
      .catch((e) => {
        // No longer silent: previously a `.catch(() => {})` here meant
        // a backend-settings parse failure left the Models panel
        // empty with zero diagnostics. The Rust loader is now
        // tolerant per-entry, so reaching this catch implies a
        // genuinely unrecoverable failure (DB open, top-level
        // command error). Surface it so the user can act.
        setError(i18n.t("settings:models_providers_load_failed", { error: String(e) }));
      });
    listAppSettingsWithPrefix(WORKSPACE_NAMING_MODEL_PREFIX)
      .then((entries) => setNamingModels(parseWorkspaceNamingModels(entries)))
      .catch(() => {});
  }, [setAgentBackends, setDefaultAgentBackendId]);

  const handleNamingModelChange = useCallback(async (backendId: string, model: string) => {
    const trimmed = model.trim();
    const key = workspaceNamingModelKey(backendId);
    setNamingModels((prev) => {
      const next = { ...prev };
      if (trimmed) {
        next[backendId] = trimmed;
      } else {
        delete next[backendId];
      }
      return next;
    });
    try {
      setError(null);
      if (trimmed) {
        await setAppSetting(key, trimmed);
      } else {
        await deleteAppSetting(key);
      }
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const saveSetting = async (key: string, value: string) => {
    try {
      setError(null);
      await setAppSetting(key, value);
    } catch (e) {
      setError(String(e));
    }
  };

  // `useModelRegistry` keeps the default-model dropdown aligned with
  // every other selector — feature flags applied.
  const registry = useModelRegistry();
  const visibleBackends = useMemo(
    () =>
      visibleProviderBackends(agentBackends, {
        alternativeBackendsEnabled,
        codexEnabled,
        antigravityEnabled,
      }),
    [agentBackends, alternativeBackendsEnabled, codexEnabled, antigravityEnabled],
  );
  const defaultModelValue = `${defaultBackend}/${defaultModel}`;

  const handleModelChange = async (value: string) => {
    const [backendId, ...modelParts] = value.includes("/")
      ? value.split("/")
      : ["anthropic", value];
    const model = modelParts.join("/");
    const match = resolveModelSelection(registry, backendId === "anthropic" ? model : value);
    const nextBackend = match?.providerId ?? backendId;
    setDefaultModel(model);
    setDefaultBackend(nextBackend);
    setDefaultAgentBackendId(nextBackend);
    await saveSetting("default_model", model);
    await saveSetting("default_agent_backend", nextBackend);
    // Keep effort and fast mode valid for the new model.
    const [effort, fastMode] = await Promise.all([
      getAppSetting("default_effort").catch(() => null),
      getAppSetting("default_fast_mode").catch(() => null),
    ]);
    const current = { effort: effort ?? defaultOf("default_effort"), fastMode: fastMode === "true" };
    const next = normalizeDefaultsForModel(model, match, current);
    if (next.fastMode !== current.fastMode) {
      await saveSetting("default_fast_mode", String(next.fastMode));
    }
    if (next.effort !== current.effort) {
      await saveSetting("default_effort", next.effort);
    }
  };

  const resetAlternativeBackendSelections = async () => {
    const [
      defaultModelSetting,
      defaultBackendSetting,
      sessionModels,
      sessionProviders,
    ] = await Promise.all([
      getAppSetting("default_model"),
      getAppSetting("default_agent_backend"),
      listAppSettingsWithPrefix("model:"),
      listAppSettingsWithPrefix("model_provider:"),
    ]);
    const store = useAppStore.getState();
    const plan = planAlternativeBackendDisableCleanup({
      defaultModel: defaultModelSetting,
      defaultBackend: defaultBackendSetting,
      sessionModels,
      sessionProviders,
      selectedModels: store.selectedModel,
      selectedProviders: store.selectedModelProvider,
    });
    await applyBackendResetPlan(plan);
  };

  // Move the default and the listed sessions back to Claude Code.
  const applyBackendResetPlan = async (plan: AlternativeBackendCleanupPlan) => {
    const store = useAppStore.getState();
    if (plan.resetDefault) {
      await setAppSetting("default_model", plan.defaultModel);
      await setAppSetting("default_agent_backend", plan.defaultBackend);
      setDefaultModel(plan.defaultModel);
      setDefaultBackend(plan.defaultBackend);
      setDefaultAgentBackendId(plan.defaultBackend);
    }

    for (const sessionId of plan.sessionIds) {
      store.setSelectedModel(sessionId, plan.defaultModel, plan.defaultBackend);
      await setAppSetting(`model:${sessionId}`, plan.defaultModel);
      await setAppSetting(`model_provider:${sessionId}`, plan.defaultBackend);
      await resetAgentSession(sessionId);
      store.clearAgentQuestion(sessionId);
      store.clearPlanApproval(sessionId);
      store.clearAgentApproval(sessionId);
    }
  };

  const resetAntigravitySelections = async () => {
    const [defaultBackendSetting, sessionProviders] = await Promise.all([
      getAppSetting("default_agent_backend"),
      listAppSettingsWithPrefix("model_provider:"),
    ]);
    await applyBackendResetPlan(
      planAntigravityGateDisable({
        defaultBackend: defaultBackendSetting,
        sessionProviders,
        selectedProviders: useAppStore.getState().selectedModelProvider,
      }),
    );
  };

  const handleAlternativeBackendsToggle = async () => {
    if (!alternativeBackendsAvailable) return;
    const next = !alternativeBackendsEnabled;
    const previous = alternativeBackendsEnabled;
    setAlternativeBackendsEnabled(next);
    try {
      setError(null);
      if (!next) {
        await resetAlternativeBackendSelections();
      }
      await setAppSetting("alternative_backends_enabled", next ? "true" : "false");
    } catch (e) {
      setAlternativeBackendsEnabled(previous);
      setError(String(e));
    }
  };

  const migrateCodexSelections = async (
    enableNative: boolean,
    backends: readonly AgentBackendConfig[],
  ) => {
    const [
      defaultBackendSetting,
      sessionModels,
      sessionProviders,
    ] = await Promise.all([
      getAppSetting("default_agent_backend"),
      listAppSettingsWithPrefix("model:"),
      listAppSettingsWithPrefix("model_provider:"),
    ]);
    const store = useAppStore.getState();
    const plan = planCodexBackendGateMigration({
      enableNative,
      defaultBackend: defaultBackendSetting,
      sessionProviders,
      selectedProviders: store.selectedModelProvider,
    });

    if (plan.resetDefault && plan.defaultBackend) {
      await setAppSetting("default_agent_backend", plan.defaultBackend);
      if (plan.toModel) {
        await setAppSetting("default_model", plan.toModel);
        setDefaultModel(plan.toModel);
      }
      setDefaultBackend(plan.defaultBackend);
      setDefaultAgentBackendId(plan.defaultBackend);
    }

    const persistedModels = new Map<string, string>();
    for (const [key, value] of sessionModels) {
      if (key.startsWith("model:")) {
        persistedModels.set(key.slice("model:".length), value);
      }
    }

    for (const sessionId of plan.sessionIds) {
      const model = resolveCodexBackendMigrationModel({
        plan,
        sessionId,
        persistedModels,
        selectedModels: store.selectedModel,
        backends,
      });
      if (model) {
        store.setSelectedModel(sessionId, model, plan.toBackend);
        await setAppSetting(`model:${sessionId}`, model);
      } else {
        store.setSelectedModelProvider(sessionId, plan.toBackend);
      }
      await setAppSetting(`model_provider:${sessionId}`, plan.toBackend);
      await resetAgentSession(sessionId);
      store.clearAgentQuestion(sessionId);
      store.clearPlanApproval(sessionId);
      store.clearAgentApproval(sessionId);
    }
  };

  // Opens or closes the Codex gate. Resolves with the providers as they are
  // now, or null when nothing was saved.
  const setCodexGate = async (next: boolean): Promise<AgentBackendConfig[] | null> => {
    const previous = codexEnabled;
    let persistedToggle = false;
    let backends: AgentBackendConfig[] = [];
    setCodexEnabled(next);
    try {
      await setAppSetting("codex_enabled", next ? "true" : "false");
      if (next) {
        await deleteAppSetting(autoDetectDisabledKey(NATIVE_CODEX_BACKEND));
      } else {
        await setAppSetting(autoDetectDisabledKey(NATIVE_CODEX_BACKEND), "true");
      }
      persistedToggle = true;
      const data = await listAgentBackends();
      backends = data.backends;
      setAgentBackends(data.backends);
      setDefaultBackend(data.default_backend_id);
      setDefaultAgentBackendId(data.default_backend_id);
      await migrateCodexSelections(next, data.backends);
      return backends;
    } catch (e) {
      setCodexEnabled(persistedToggle ? next : previous);
      setError(String(e));
      return persistedToggle ? backends : null;
    }
  };

  // Mirrors `setCodexGate`: turning the switch off by hand records the
  // auto-detect opt-out, so startup detection of `agy` won't turn it back on;
  // turning it on clears the opt-out.
  const setAntigravityGate = async (next: boolean): Promise<AgentBackendConfig[] | null> => {
    const previous = antigravityEnabled;
    let persistedToggle = false;
    setAntigravityEnabled(next);
    try {
      if (next) {
        await setAppSetting("antigravity_enabled", "true");
        await deleteAppSetting(autoDetectDisabledKey(ANTIGRAVITY_BACKEND));
      } else {
        // Opt-out first: if the second write fails, detection still can't
        // turn the switch back on behind the user's back.
        await setAppSetting(autoDetectDisabledKey(ANTIGRAVITY_BACKEND), "true");
        await setAppSetting("antigravity_enabled", "false");
      }
      persistedToggle = true;
      if (!next) await resetAntigravitySelections();
    } catch (e) {
      setAntigravityEnabled(persistedToggle ? next : previous);
      setError(String(e));
    }
    // Antigravity stays in the provider list while its gate is closed.
    return persistedToggle ? useAppStore.getState().agentBackends : null;
  };

  // Codex and Antigravity have a gate (`codex_enabled`) and, like every other
  // provider, an on/off flag of their own. One switch sets both. The core
  // refuses to save a provider whose gate is closed, hence the order.
  const setGatedProvider = async (
    kind: "codex_native" | "antigravity",
    gateOpen: boolean,
    next: boolean,
  ) => {
    if (!alternativeBackendsAvailable) return;
    setError(null);
    const setGate = kind === "codex_native" ? setCodexGate : setAntigravityGate;
    const saveFlag = async (list: readonly AgentBackendConfig[], enabled: boolean) => {
      const backend = list.find((b) => b.kind === kind);
      if (backend && backend.enabled !== enabled) {
        setAgentBackends(await saveAgentBackend({ ...backend, enabled }));
        return true;
      }
      return false;
    };
    try {
      if (next) {
        const list = gateOpen ? agentBackends : await setGate(true);
        if (list) await saveFlag(list, true);
      } else {
        const changed = await saveFlag(agentBackends, false);
        if (gateOpen && (await setGate(false)) === null && changed) {
          // The gate stayed open: put the flag back, so the switch still
          // tells the truth.
          await saveFlag(useAppStore.getState().agentBackends, true);
        }
      }
    } catch (e) {
      setError(String(e));
    }
  };

  // Claude opens in its own terminal and keeps its own choice there; the
  // default model reaches only the other agents.
  const selectedDefaultModel = registry.find(
    (m) => (m.providerId ?? "anthropic") === defaultBackend && m.id === defaultModel,
  );
  const claudeDefault = reasoningVariantForModel(selectedDefaultModel) === "claude";
  const otherBackends = visibleBackends.filter(
    (b) => b.kind !== "codex_native" && b.kind !== "antigravity",
  );
  const backendProps = {
    namingModels,
    onNamingModelChange: (backendId: string, model: string) =>
      void handleNamingModelChange(backendId, model),
    onBackends: setAgentBackends,
  };

  return (
    <div>
      <SectionTitle>{t("nav_agents_providers")}</SectionTitle>
      <p className={styles.sectionDescription}>{t("models_providers_desc")}</p>

      {error && <div className={styles.error}>{error}</div>}

      {backendWarnings.length > 0 && (
        <div className={styles.backendWarningBanner} role="status" aria-live="polite">
          <div className={styles.backendWarningTitle}>
            {t("models_backend_warnings_title")}
          </div>
          <ul className={styles.backendWarningList}>
            {backendWarnings.map((msg, i) => (
              <li key={i}>{msg}</li>
            ))}
          </ul>
          <div className={styles.backendWarningHint}>
            {t("models_backend_warnings_hint")}
          </div>
        </div>
      )}

      <SettingGroup>
        <SettingRow
          id="default-model"
          label={t("models_default_model")}
          description={
            <>
              {t("models_default_model_desc")}
              {claudeDefault && <div>{t("models_claude_cli_hint", { command: "/model" })}</div>}
            </>
          }
          modified={
            isKeyModified("default_model", defaultModel) ||
            isKeyModified("default_agent_backend", defaultBackend)
          }
          onReset={() =>
            void handleModelChange(
              `${defaultOf("default_agent_backend")}/${defaultOf("default_model")}`,
            )
          }
        >
          <div className={styles.defaultModelPickerWrapper}>
            <SearchableSelect
              options={registry.map((m) => ({
                value: m.providerQualifiedId ?? `anthropic/${m.id}`,
                label: m.providerLabel ? `${m.providerLabel} / ${m.label}` : m.label,
              }))}
              value={defaultModelValue}
              onChange={handleModelChange}
              ariaLabel={t("models_default_model")}
            />
          </div>
        </SettingRow>
      </SettingGroup>

      <SettingGroup>
        <GatedProvider
          id="codex"
          name={t("models_codex")}
          switchLabel={t("models_codex_aria")}
          description={t(alternativeBackendsAvailable ? "models_codex_desc" : "models_codex_unavailable_desc")}
          backend={agentBackends.find((b) => b.kind === "codex_native")}
          gateOpen={codexEnabled}
          available={alternativeBackendsAvailable}
          onChange={(next) => void setGatedProvider("codex_native", codexEnabled, next)}
          {...backendProps}
        />
        <GatedProvider
          id="antigravity"
          name={t("models_antigravity")}
          switchLabel={t("models_antigravity_aria")}
          description={t(
            alternativeBackendsAvailable
              ? "models_antigravity_desc"
              : "models_antigravity_unavailable_desc",
          )}
          backend={agentBackends.find((b) => b.kind === "antigravity")}
          gateOpen={antigravityEnabled}
          available={alternativeBackendsAvailable}
          onChange={(next) => void setGatedProvider("antigravity", antigravityEnabled, next)}
          {...backendProps}
        />
      </SettingGroup>

      <SettingGroup>
        <SettingRow
          id="alternative-backends"
          label={t("models_alternative_backends")}
          description={t(
            alternativeBackendsAvailable
              ? "models_alternative_backends_desc"
              : "models_alternative_backends_unavailable_desc",
          )}
          modified={isKeyModified("alternative_backends_enabled", String(alternativeBackendsEnabled))}
          onReset={() => {
            if (alternativeBackendsEnabled) void handleAlternativeBackendsToggle();
          }}
        >
          <SettingToggle
            checked={alternativeBackendsEnabled}
            label={t("models_alternative_backends_aria")}
            disabled={!alternativeBackendsAvailable}
            onChange={() => void handleAlternativeBackendsToggle()}
          />
        </SettingRow>
        <OtherProviders
          backends={otherBackends}
          existingIds={agentBackends.map((b) => b.id)}
          canAdd={alternativeBackendsAvailable && alternativeBackendsEnabled}
          {...backendProps}
        />
      </SettingGroup>
    </div>
  );
}

interface BackendProps {
  namingModels: Record<string, string>;
  onNamingModelChange: (backendId: string, model: string) => void;
  onBackends: (backends: AgentBackendConfig[]) => void;
}

/** Codex or Antigravity: one switch while it is off, the whole card while on. */
function GatedProvider({
  id,
  name,
  switchLabel,
  description,
  backend,
  gateOpen,
  available,
  onChange,
  namingModels,
  onNamingModelChange,
  onBackends,
}: BackendProps & {
  id: string;
  name: string;
  switchLabel: string;
  description: string;
  /** Undefined for Codex while its gate is closed: the core doesn't list it. */
  backend: AgentBackendConfig | undefined;
  gateOpen: boolean;
  available: boolean;
  onChange: (next: boolean) => void;
}) {
  if (backend && gateOpen && backend.enabled) {
    return (
      <BackendCard
        backend={backend}
        gate={{ id, switchLabel, description, disabled: !available, onTurnOff: () => onChange(false) }}
        namingModel={namingModels[backend.id] ?? ""}
        onNamingModelChange={(model) => onNamingModelChange(backend.id, model)}
        onSaved={onBackends}
      />
    );
  }
  return (
    <SettingRow id={id} label={name} description={description}>
      <SettingToggle
        checked={false}
        label={switchLabel}
        disabled={!available}
        onChange={() => onChange(true)}
      />
    </SettingRow>
  );
}

function OtherProviders({
  backends,
  existingIds,
  canAdd,
  namingModels,
  onNamingModelChange,
  onBackends,
}: BackendProps & {
  backends: AgentBackendConfig[];
  existingIds: string[];
  canAdd: boolean;
}) {
  return (
    <>
      {groupBackendCards(backends).map((item) =>
        item.kind === "endpoints" ? (
          // Every API endpoint lives in this one card, as tabs.
          <ApiEndpointsCard
            key="api-endpoints"
            endpoints={item.endpoints}
            existingIds={existingIds}
            canAdd={canAdd}
            onSaved={onBackends}
            renderEndpoint={(endpoint, heading) => (
              <BackendCard
                key={endpoint.id}
                backend={endpoint}
                heading={heading}
                namingModel={namingModels[endpoint.id] ?? ""}
                onNamingModelChange={(model) => onNamingModelChange(endpoint.id, model)}
                onSaved={onBackends}
              />
            )}
          />
        ) : (
          <BackendCard
            key={item.backend.id}
            backend={item.backend}
            namingModel={namingModels[item.backend.id] ?? ""}
            onNamingModelChange={(model) => onNamingModelChange(item.backend.id, model)}
            onSaved={onBackends}
          />
        ),
      )}
      {canAdd && <AcpBackendAddForm existingIds={existingIds} onSaved={onBackends} />}
    </>
  );
}

/** What a provider with its own gate changes on its card. */
interface ProviderGate {
  /** Row id, so a search hit finds the card. */
  id: string;
  switchLabel: string;
  description: string;
  disabled: boolean;
  onTurnOff: () => void;
}

function BackendCard({
  backend,
  heading,
  gate,
  namingModel,
  onNamingModelChange,
  onSaved,
}: {
  backend: AgentBackendConfig;
  /** Drawn in place of the card's own title, for a card that shows one of
   *  several backends: the API endpoints card puts its tabs here, and the
   *  selected tab renames the endpoint this card is showing. */
  heading?: EndpointHeading;
  gate?: ProviderGate;
  namingModel: string;
  onNamingModelChange: (model: string) => void;
  onSaved: (backends: AgentBackendConfig[]) => void;
}) {
  const { t } = useTranslation("settings");
  const [draft, setDraft] = useState(backend);
  const [secret, setSecret] = useState("");
  const [status, setStatus] = useState<string | null>(null);
  const [statusModelCount, setStatusModelCount] = useState<number | null>(null);
  const [cardError, setCardError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [saving, setSaving] = useState(false);
  const lastSavedDraftRef = useRef("");
  const draftSaveSeqRef = useRef(0);
  const secretSaveSeqRef = useRef(0);

  useEffect(() => {
    lastSavedDraftRef.current = JSON.stringify(backend);
    setDraft(backend);
    setSecret("");
    setStatus(null);
    setStatusModelCount(null);
    setCardError(null);
    setBusy(false);
    setSaving(false);
  }, [backend]);

  const discoveredModels = dedupeBackendModels(draft.discovered_models);
  const manualModels = dedupeBackendModels(draft.manual_models);
  // The OpenAI API card doubles as the OpenAI-compatible endpoint card. Its
  // catalog can be huge, so it gets a checklist (`BackendModelList`) instead
  // of the read-only chips, and its default is chosen among the checked rows.
  const curatesModels = supportsModelCuration(draft);
  const modelOptions = curatesModels
    ? backendModelRows(draft).filter((row) => row.selected)
    : dedupeBackendModels([...discoveredModels, ...manualModels]);
  const manualModelText = manualModels.map((m) => m.id).join(", ");
  const discoveryBackend = isDiscoveryBackend(draft);
  const usesCodexCliAuth = draft.kind === "codex_subscription" || draft.kind === "codex_native";
  const usesAntigravityCliAuth = draft.kind === "antigravity";
  const usesCustomAcp = draft.kind === "custom_acp";
  const usesCliAuth = usesCodexCliAuth || usesAntigravityCliAuth || usesCustomAcp;
  const showBaseUrl = !usesCliAuth;
  const showSecret = !usesCliAuth;
  const showManualModels =
    draft.kind === "custom_anthropic" ||
    draft.kind === "custom_openai" ||
    draft.kind === "custom_acp";
  const showTestButton = shouldShowBackendTestButton(draft);
  const actualModelCount = countBackendModels(draft);
  const displayModelCount = actualModelCount > 0 ? actualModelCount : statusModelCount ?? 0;
  const selectedDefaultModel = modelOptions.some((model) => model.id === draft.default_model)
    ? draft.default_model ?? ""
    : "";

  const applySavedBackends = (saved: AgentBackendConfig[]) => {
    onSaved(saved);
    const refreshed = saved.find((item) => item.id === draft.id);
    if (refreshed) {
      setDraft(refreshed);
    }
    return refreshed;
  };

  const persistDraft = useCallback(async (nextDraft: AgentBackendConfig) => {
    const saved = await saveAgentBackend(nextDraft);
    onSaved(saved);
    const refreshed = saved.find((item) => item.id === nextDraft.id);
    lastSavedDraftRef.current = JSON.stringify(refreshed ?? nextDraft);
    return saved;
  }, [onSaved]);

  useEffect(() => {
    const serialized = JSON.stringify(draft);
    if (serialized === lastSavedDraftRef.current) return;
    const seq = draftSaveSeqRef.current + 1;
    draftSaveSeqRef.current = seq;
    setSaving(true);
    const handle = window.setTimeout(() => {
      void persistDraft(draft)
        .then(() => {
          if (draftSaveSeqRef.current !== seq) return;
          setStatusModelCount(null);
          setStatus(t("models_backend_status_saved"));
          setCardError(null);
        })
        .catch((e) => {
          if (draftSaveSeqRef.current !== seq) return;
          setCardError(formatBackendError(e, draft));
        })
        .finally(() => {
          if (draftSaveSeqRef.current === seq) setSaving(false);
        });
    }, 450);
    return () => window.clearTimeout(handle);
  }, [draft, persistDraft, t]);

  useEffect(() => {
    if (!secret) return;
    const seq = secretSaveSeqRef.current + 1;
    secretSaveSeqRef.current = seq;
    setSaving(true);
    const handle = window.setTimeout(() => {
      void saveAgentBackendSecret({ backend_id: draft.id, value: secret })
        .then(() => {
          if (secretSaveSeqRef.current !== seq) return;
          setSecret("");
          setStatus(t("models_backend_status_saved"));
          setCardError(null);
        })
        .catch((e) => {
          if (secretSaveSeqRef.current !== seq) return;
          setCardError(formatBackendError(e, draft));
        })
        .finally(() => {
          if (secretSaveSeqRef.current === seq) setSaving(false);
        });
    }, 650);
    return () => window.clearTimeout(handle);
  }, [draft, secret, t]);

  const persistCurrentDraft = async () => {
    if (secret) {
      await saveAgentBackendSecret({ backend_id: draft.id, value: secret });
      setSecret("");
    }
    return persistDraft(draft);
  };

  const refresh = async () => {
    try {
      setCardError(null);
      setBusy(true);
      await persistCurrentDraft();
      const saved = await refreshAgentBackendModels(draft.id);
      const refreshed = applySavedBackends(saved);
      const count = (refreshed?.discovered_models.length ?? 0) + (refreshed?.manual_models.length ?? 0);
      setStatusModelCount(count);
      setStatus(t("models_backend_status_refreshed", { count }));
    } catch (e) {
      setCardError(formatBackendError(e, draft));
    } finally {
      setBusy(false);
    }
  };

  const test = async () => {
    try {
      setCardError(null);
      setBusy(true);
      await persistCurrentDraft();
      const result = await testAgentBackend(draft.id);
      let refreshed: AgentBackendConfig | undefined;
      if (result.backends) {
        refreshed = applySavedBackends(result.backends);
      } else if (result.ok && discoveryBackend) {
        const saved = await refreshAgentBackendModels(draft.id);
        refreshed = applySavedBackends(saved);
      }
      const count = refreshed ? countBackendModels(refreshed) : parseModelCount(result.message);
      setStatusModelCount(count);
      if (result.ok) {
        setStatus(result.message);
      } else {
        // A failed test (for example a key the endpoint refused) is an
        // error to act on, not a passing status line.
        setStatus(null);
        setCardError(result.message);
      }
    } catch (e) {
      setCardError(formatBackendError(e, draft));
    } finally {
      setBusy(false);
    }
  };

  const updateModels = (value: string) => {
    setDraft({
      ...draft,
      manual_models: value
        .split(",")
        .map((m) => m.trim())
        .filter(Boolean)
        .map((id) => ({
          id,
          label: id,
          context_window_tokens: draft.context_window_default,
          discovered: false,
        })),
    });
  };

  // An endpoint other than OpenAI's own may speak either protocol, so the
  // card says which one it found and lets the user force one.
  const endpointCard = draft.kind === "openai_api";
  // The Protocol field is always on the card so the form does not reflow
  // while a Base URL is typed. It is locked only once the URL names
  // OpenAI's own API, which speaks OpenAI Responses and nothing else; with
  // no URL yet, the protocol can be picked first.
  const protocolIsChoice = protocolIsSelectable(draft);
  const detectedProtocol = showsApiProtocol(draft)
    ? detectedApiProtocol(draft)
    : protocolIsChoice
      ? null
      : "openai_responses";
  const protocolLabel = (protocol: "anthropic_messages" | "openai_responses") =>
    t(
      protocol === "anthropic_messages"
        ? "models_backend_protocol_anthropic"
        : "models_backend_protocol_openai",
    );
  const effectiveProtocol = !endpointCard
    ? null
    : protocolIsChoice
      ? (draft.api_protocol ?? detectedProtocol)
      : detectedProtocol;
  const protocolField = endpointCard && (
    <label className={styles.backendField}>
      <span className={styles.backendFieldLabel}>{t("models_backend_protocol")}</span>
      <select
        className={styles.select}
        // A choice left over from another Base URL does not apply to
        // OpenAI's own API, so it is not shown as if it did.
        value={protocolIsChoice ? apiProtocolValue(draft) : ""}
        disabled={!protocolIsChoice}
        title={protocolIsChoice ? undefined : t("models_backend_protocol_openai_only")}
        onChange={(e) =>
          setDraft({ ...draft, api_protocol: apiProtocolFromValue(e.target.value) })
        }
      >
        <option value="">
          {detectedProtocol
            ? t("models_backend_protocol_auto_detected", {
                protocol: protocolLabel(detectedProtocol),
              })
            : t("models_backend_protocol_auto")}
        </option>
        <option value="anthropic_messages">{protocolLabel("anthropic_messages")}</option>
        <option value="openai_responses">{protocolLabel("openai_responses")}</option>
      </select>
    </label>
  );

  const secretField = showSecret && (
    <label className={styles.backendField}>
      <span className={styles.backendFieldLabel}>{t("models_backend_secret")}</span>
      <input
        className={styles.input}
        type="password"
        value={secret}
        placeholder={draft.has_secret ? t("models_backend_secret_saved") : t("models_backend_secret")}
        onChange={(e) => setSecret(e.target.value)}
      />
    </label>
  );

  return (
    <div className={styles.settingRow} data-setting-id={gate?.id}>
      <div className={styles.settingInfo}>
        {/* This card reaches whatever endpoint its Base URL names, OpenAI's
            or not, so it is headed by what it is. The endpoint's own name
            ("OpenAI API", or one taken from the host) sits in the summary
            line, renamable in place, and heads its models in the chat
            model picker. */}
        {heading ? (
          heading({
            label: draft.label,
            onRename: (label) => setDraft({ ...draft, label }),
          })
        ) : (
          <div className={styles.settingLabel}>
            {endpointCard ? t("models_backend_api_endpoints") : draft.label}
          </div>
        )}
        {gate && <div className={styles.settingDescription}>{gate.description}</div>}
        <div className={styles.settingDescription}>
          {/* An API endpoint's name is its tab, so the line starts with the
              protocol. Shown without tabs, the name leads the line instead. */}
          {!endpointCard ? (
            // A provider with its own switch is named by its title alone.
            gate ? "" : `${draft.kind} · `
          ) : (
            <>
              {!heading && (
                <>
                  <EditableBackendName
                    label={draft.label}
                    fallback={DEFAULT_OPENAI_API_LABEL}
                    onCommit={(label) => setDraft({ ...draft, label })}
                  />
                  {" · "}
                </>
              )}
              {effectiveProtocol ? `${protocolLabel(effectiveProtocol)} · ` : ""}
            </>
          )}
          {t("models_backend_model_count", { count: displayModelCount })}
          {saving ? ` · ${t("models_backend_status_saving")}` : ""}
          {status ? ` · ${status}` : ""}
        </div>
        {cardError && (
          <div className={styles.backendError} role="alert">
            {cardError}
          </div>
        )}
        <div
          className={
            endpointCard
              ? `${styles.backendForm} ${styles.backendFormPairs}`
              : styles.backendForm
          }
        >
          {showBaseUrl && (
            <label className={styles.backendField}>
              <span className={styles.backendFieldLabel}>{t("models_backend_base_url")}</span>
              <input
                className={styles.input}
                value={draft.base_url ?? ""}
                // Left empty, this card talks to OpenAI's own API; say so
                // rather than leaving the default invisible.
                placeholder={endpointCard ? OPENAI_API_BASE_URL : t("models_backend_base_url")}
                onChange={(e) => setDraft({ ...draft, base_url: e.target.value || null })}
              />
            </label>
          )}
          {usesCustomAcp && (
            <>
              <label className={styles.backendField}>
                <span className={styles.backendFieldLabel}>{t("models_acp_command_label")}</span>
                <input
                  className={styles.input}
                  value={draft.command ?? ""}
                  placeholder={t("models_acp_command_placeholder")}
                  onChange={(e) => setDraft({ ...draft, command: e.target.value || null })}
                />
              </label>
              <label className={styles.backendField}>
                <span className={styles.backendFieldLabel}>{t("models_acp_args_label")}</span>
                <input
                  className={styles.input}
                  value={(draft.args ?? []).join(" ")}
                  placeholder={t("models_acp_args_placeholder")}
                  onChange={(e) => setDraft({ ...draft, args: parseAcpArgs(e.target.value) })}
                />
              </label>
            </>
          )}
          {curatesModels && secretField}
          {protocolField}
          {discoveryBackend || modelOptions.length > 0 ? (
            // `SearchableSelect` renders a `<button>` trigger and a
            // popover containing more buttons. Nesting interactive
            // controls inside a `<label>` produces ambiguous click /
            // focus behavior for keyboard and assistive-tech users, so
            // pair the field with a labeled `<div>` and let
            // `SearchableSelect`'s `aria-labelledby` carry the name.
            <div className={styles.backendField}>
              <span
                id={`${draft.id}-default-model-label`}
                className={styles.backendFieldLabel}
              >
                {t("models_backend_default_model")}
              </span>
              <SearchableSelect
                options={modelOptions.map((model) => ({
                  value: model.id,
                  label: model.label || model.id,
                }))}
                value={selectedDefaultModel}
                onChange={(next) =>
                  setDraft({ ...draft, default_model: next || null })
                }
                autoOption={{ value: "", label: t("models_backend_default_auto") }}
                ariaLabelledBy={`${draft.id}-default-model-label`}
              />
            </div>
          ) : (
            <label className={styles.backendField}>
              <span className={styles.backendFieldLabel}>{t("models_backend_default_model")}</span>
              <input
                className={styles.input}
                value={draft.default_model ?? ""}
                placeholder={t("models_backend_default_model")}
                onChange={(e) => setDraft({ ...draft, default_model: e.target.value || null })}
              />
            </label>
          )}
          {namesWorkspaces(draft) && (
            <WorkspaceNamingModelField
              backend={draft}
              value={namingModel}
              onChange={onNamingModelChange}
              isDiscoveryBackend={discoveryBackend}
            />
          )}
        </div>
        {curatesModels && (
          <BackendModelList
            backend={draft}
            onChange={(patch) => setDraft({ ...draft, ...patch })}
          />
        )}
        {!curatesModels && (
        <div className={styles.backendForm}>
          {discoveryBackend && (
            // Expandable `<button>` headers don't belong inside a
            // `<label>`; use a `<div>` + labeled span connected via aria.
            <div
              className={styles.backendField}
              role="group"
              aria-labelledby={`${draft.id}-discovered-models-label`}
            >
              <span
                id={`${draft.id}-discovered-models-label`}
                className={styles.backendFieldLabel}
              >
                {t("models_backend_discovered_models")}
              </span>
              <div className={styles.modelChipList}>
                {discoveredModels.length > 0 ? (
                  discoveredModels.map((model) => (
                    <span key={model.id} className={styles.modelChip}>{model.label || model.id}</span>
                  ))
                ) : (
                  <span className={styles.modelChipEmpty}>{t("models_backend_no_discovered_models")}</span>
                )}
              </div>
            </div>
          )}
          {showManualModels && (
            <label className={styles.backendField}>
              <span className={styles.backendFieldLabel}>{t("models_backend_manual_models")}</span>
              <input
                className={styles.input}
                value={manualModelText}
                placeholder={t("models_backend_manual_models_placeholder")}
                onChange={(e) => updateModels(e.target.value)}
              />
            </label>
          )}
          {secretField}
        </div>
        )}
      </div>
      <div className={styles.settingControl}>
        <div className={styles.backendActions}>
          <button
            className={styles.toggle}
            role="switch"
            aria-checked={draft.enabled}
            aria-label={gate ? gate.switchLabel : t("models_backend_enabled")}
            data-checked={draft.enabled}
            disabled={gate?.disabled}
            onClick={() =>
              gate ? gate.onTurnOff() : setDraft({ ...draft, enabled: !draft.enabled })
            }
          >
            <div className={styles.toggleKnob} />
          </button>
          {showTestButton && (
            <button className={styles.iconBtn} onClick={test} disabled={busy}>{t("models_backend_test")}</button>
          )}
          {discoveryBackend && (
            <button className={styles.iconBtn} onClick={refresh} disabled={busy}>{t("models_backend_refresh")}</button>
          )}
          {usesCodexCliAuth && (
            <button className={styles.iconBtn} onClick={() => void launchCodexLogin()} disabled={busy}>
              {t("models_backend_login")}
            </button>
          )}
          {usesAntigravityCliAuth && (
            <button
              className={styles.iconBtn}
              onClick={() => void launchAntigravityLogin()}
              disabled={busy}
            >
              {t("models_backend_antigravity_login")}
            </button>
          )}
          {(usesCustomAcp || isAddedApiEndpoint(draft)) && (
            <button
              className={styles.iconBtn}
              disabled={busy}
              onClick={() => {
                setBusy(true);
                void deleteAgentBackend(draft.id)
                  .then((remaining) => onSaved(remaining))
                  .catch((e) => setCardError(formatBackendError(e, draft)))
                  .finally(() => setBusy(false));
              }}
            >
              {t("models_acp_remove")}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

function dedupeBackendModels(models: AgentBackendConfig["manual_models"]) {
  const seen = new Set<string>();
  return models.filter((model) => {
    if (!model.id || seen.has(model.id)) return false;
    seen.add(model.id);
    return true;
  });
}

function countBackendModels(backend: AgentBackendConfig) {
  return dedupeBackendModels([...backend.discovered_models, ...backend.manual_models]).length;
}

function parseModelCount(message: string) {
  const match = message.match(/Found\s+(\d+)\s+model/i);
  return match ? Number(match[1]) : null;
}

/** Claude Code names its own branches, and every provider of another kind runs
 *  through Claude Code, so the naming model reaches only these. */
function namesWorkspaces(backend: AgentBackendConfig) {
  return (
    backend.kind === "codex_native" ||
    backend.kind === "antigravity" ||
    backend.kind === "custom_acp"
  );
}

function isDiscoveryBackend(backend: AgentBackendConfig) {
  return (
    backend.model_discovery ||
    backend.kind === "ollama" ||
    backend.kind === "openai_api" ||
    backend.kind === "codex_native" ||
    backend.kind === "antigravity" ||
    backend.kind === "custom_acp"
  );
}
