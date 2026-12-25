import { invoke } from "@tauri-apps/api/core";
import type { OwlroomPluginInfo } from "../types/owlroomPlugins";

/**
 * Snapshot of every discovered Owlroom Lua plugin, ordered by kind
 * (SCM first, then env-provider) and then by name. Cheap — reads
 * in-memory registry state plus an app_settings scan. No plugin VMs
 * are spun up.
 */
export function listOwlroomPlugins(): Promise<OwlroomPluginInfo[]> {
  return invoke("list_owlroom_plugins");
}

/** Globally enable/disable a plugin. Takes effect immediately. */
export function setOwlroomPluginEnabled(
  pluginName: string,
  enabled: boolean,
): Promise<void> {
  return invoke("set_owlroom_plugin_enabled", { pluginName, enabled });
}

/**
 * Persist a user override for a manifest-declared setting. Pass
 * `null` to clear the override (reverts to the manifest default).
 */
export function setOwlroomPluginSetting(
  pluginName: string,
  key: string,
  value: unknown,
): Promise<void> {
  return invoke("set_owlroom_plugin_setting", {
    pluginName,
    key,
    value,
  });
}

/**
 * Persist a per-repo plugin setting under
 * `repo:{repo_id}:plugin:{plugin_name}:setting:{key}` in
 * `app_settings`. Pass `null` to clear the override (reverts to the
 * global plugin setting / manifest default).
 *
 * The plugin runtime merges per-repo entries on top of global
 * overrides regardless of whether the key is declared in the
 * manifest schema, so this endpoint is used both for:
 * - **Manifest-declared settings** (e.g. `timeout_seconds`) — the
 *   per-repo "Settings" drawer renders these as a form, with a
 *   "Use global default" button to clear.
 * - **Internal runtime keys** (e.g. mise `repo_trust = "allow"` or
 *   direnv approved `.envrc` digests) that are intentionally NOT in
 *   the manifest schema and never appear as a user-facing form
 *   field. The trust prompt/backend trust command path is the sole
 *   writer for those.
 *
 * Callers are responsible for not exposing internal keys as
 * editable UI; the runtime applies whatever's stored.
 */
export function setOwlroomPluginRepoSetting(
  repoId: string,
  pluginName: string,
  key: string,
  value: unknown,
): Promise<void> {
  return invoke("set_owlroom_plugin_repo_setting", {
    repoId,
    pluginName,
    key,
    value,
  });
}

/**
 * Read the per-repo override map for a plugin in a specific repo.
 * Returns only the keys with overrides set — keys without an override
 * are omitted (the runtime falls back to the global plugin setting
 * for those). Used by the Repo Settings → Environment subsection to
 * pre-fill the form.
 */
export function getOwlroomPluginRepoSettings(
  repoId: string,
  pluginName: string,
): Promise<Record<string, unknown>> {
  return invoke("get_owlroom_plugin_repo_settings", {
    repoId,
    pluginName,
  });
}

/**
 * Reseed bundled plugins from the in-binary tarball, preserving any
 * user-modified `init.lua` files. Returns per-plugin warning strings
 * so the UI can surface which plugins were skipped (and why).
 */
export function reseedBundledPlugins(): Promise<string[]> {
  return invoke("reseed_bundled_plugins");
}

/** A built-in (Rust-implemented) Owlroom plugin — currently just the
 *  `send_to_user` MCP tool that lets the agent deliver files inline. */
export interface BuiltinPluginInfo {
  name: string;
  title: string;
  description: string;
  enabled: boolean;
}

/** Snapshot of every shipped built-in plugin and its enabled state. */
export function listBuiltinOwlroomPlugins(): Promise<BuiltinPluginInfo[]> {
  return invoke("list_builtin_owlroom_plugins");
}

/** Toggle a built-in plugin on/off. Takes effect on the next agent spawn. */
export function setBuiltinOwlroomPluginEnabled(
  pluginName: string,
  enabled: boolean,
): Promise<void> {
  return invoke("set_builtin_owlroom_plugin_enabled", {
    pluginName,
    enabled,
  });
}
