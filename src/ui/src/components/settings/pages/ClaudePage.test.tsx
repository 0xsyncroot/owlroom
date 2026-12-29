// @vitest-environment happy-dom

import { act } from "react";
import { beforeEach, afterEach, describe, expect, it, vi } from "vitest";
import type { ClaudeAuthStatus } from "../../../services/tauri";

const appStore = vi.hoisted(() => ({
  claudeDefaultView: "chat",
  setClaudeDefaultView: vi.fn(),
  settingsFocus: null as string | null,
  clearSettingsFocus: vi.fn(),
  claudeAuthFailure: null as { messageId: string | null; error: string } | null,
  setClaudeAuthFailure: vi.fn(),
  setResolvedClaudeAuthFailureMessageId: vi.fn(),
  claudeAuthMethod: null as string | null,
  claudeSignIn: null,
  claudeLogin: null as { manualUrl: string | null } | null,
  setClaudeLogin: vi.fn((login: { manualUrl: string | null } | null) => {
    appStore.claudeLogin = login;
  }),
  setClaudeAuthMethod: vi.fn((method: string | null) => {
    appStore.claudeAuthMethod = method;
  }),
}));

const serviceMocks = vi.hoisted(() => ({
  getAppSetting: vi.fn((_key: string) => Promise.resolve(null as string | null)),
  setAppSetting: vi.fn(() => Promise.resolve()),
  getClaudeAuthStatus: vi.fn<() => Promise<ClaudeAuthStatus>>(),
  claudeAuthLogin: vi.fn(() => Promise.resolve()),
  submitClaudeAuthCode: vi.fn(() => Promise.resolve()),
  cancelClaudeAuthLogin: vi.fn(() => Promise.resolve()),
}));

const eventMocks = vi.hoisted(() => ({
  listeners: new Map<string, Array<(event: { payload: unknown }) => void>>(),
  emit(event: string, payload: unknown) {
    for (const listener of this.listeners.get(event) ?? []) {
      listener({ payload });
    }
  },
  reset() {
    this.listeners.clear();
  },
}));

vi.mock("../../../stores/useAppStore", () => {
  const useAppStore = <T,>(selector: (state: typeof appStore) => T): T =>
    selector(appStore);
  useAppStore.getState = () => appStore;
  return { useAppStore };
});

vi.mock("../../../services/tauri", () => serviceMocks);
vi.mock("../../../services/tauri/claudeSignIn", () => ({
  isClaudeSignedIn: () => Promise.resolve(null),
  getClaudeSignIn: () => Promise.resolve({ in_use: false, saved: null }),
}));
vi.mock("../../auth/ClaudeAccountsSetting", () => ({ ClaudeAccountsSetting: () => null }));
vi.mock("../sections/ClaudeFlagsSettings", () => ({ ClaudeFlagsSettings: () => null }));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((event: string, callback: (event: { payload: unknown }) => void) => {
    const listeners = eventMocks.listeners.get(event) ?? [];
    listeners.push(callback);
    eventMocks.listeners.set(event, listeners);
    return Promise.resolve(() => {
      const current = eventMocks.listeners.get(event) ?? [];
      eventMocks.listeners.set(
        event,
        current.filter((listener) => listener !== callback),
      );
    });
  }),
}));

vi.mock("react-i18next", () => ({
  initReactI18next: { type: "3rdParty", init: () => undefined },
  useTranslation: () => ({
    t: (key: string) => key,
  }),
}));

import { cleanupUi, renderUi } from "../../ui/test-render";
import { ClaudePage } from "./ClaudePage";

const renderClaudePage = async () => (await renderUi(<ClaudePage />)).container;

// The sign-in row stood on the page of the providers before.
describe("ClaudePage", () => {
  beforeEach(() => {
    appStore.settingsFocus = null;
    appStore.claudeAuthFailure = null;
    appStore.claudeLogin = null;
    vi.clearAllMocks();
    eventMocks.reset();
    serviceMocks.getClaudeAuthStatus.mockReset();
    serviceMocks.getClaudeAuthStatus.mockResolvedValue({
      state: "signed_out",
      loggedIn: false,
      verified: false,
      authMethod: null,
      apiProvider: null,
      message: null,
    });
  });

  afterEach(cleanupUi);

  it("has how a session opens and with which permissions once each", async () => {
    const container = await renderClaudePage();
    for (const id of ["claude-session-view", "claude-open-mode", "claude-rest", "claude-usage-data"]) {
      expect(container.querySelectorAll(`[data-setting-id='${id}']`), id).toHaveLength(1);
    }
  });

  it("checks Claude Code auth status", async () => {
    serviceMocks.getClaudeAuthStatus.mockResolvedValue({
      state: "signed_in",
      loggedIn: true,
      verified: false,
      authMethod: "oauth_token",
      apiProvider: "firstParty",
      message: null,
    });

    const container = await renderClaudePage();
    await act(async () => {
      await Promise.resolve();
    });

    expect(serviceMocks.getClaudeAuthStatus).toHaveBeenCalledTimes(1);
    expect(container.textContent).toContain("auth_setting_label");
    expect(container.textContent).toContain("auth_status_signed_in");
  });

  it("honors the Claude auth focus target", async () => {
    appStore.settingsFocus = "claude-auth";
    await renderClaudePage();
    await act(async () => {
      await Promise.resolve();
    });

    expect(appStore.clearSettingsFocus).toHaveBeenCalledTimes(1);
  });

  it("keeps the Claude Code browser-code sign-in flow working", async () => {
    const container = await renderClaudePage();
    await act(async () => {
      await Promise.resolve();
    });

    const signIn = Array.from(container.querySelectorAll("button")).find((button) =>
      button.textContent?.includes("auth_sign_in"),
    );
    expect(signIn).not.toBeUndefined();
    await act(async () => {
      signIn?.click();
      await Promise.resolve();
    });
    await act(async () => {
      eventMocks.emit("auth://login-progress", {
        stream: "stdout",
        line: "If the browser didn't open, visit: https://claude.ai/auth/code",
      });
      await Promise.resolve();
    });

    const codeInput = container.querySelector<HTMLInputElement>(
      'input[placeholder="auth_code_placeholder"]',
    );
    expect(codeInput).not.toBeNull();
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(
        codeInput,
        "  abc-123  ",
      );
      codeInput!.dispatchEvent(new Event("input", { bubbles: true }));
      await Promise.resolve();
    });
    const submit = Array.from(container.querySelectorAll("button")).find((button) =>
      button.textContent?.includes("auth_submit_code"),
    );
    expect(submit?.disabled).toBe(false);
    await act(async () => {
      submit?.click();
      await Promise.resolve();
    });

    expect(serviceMocks.claudeAuthLogin).toHaveBeenCalledTimes(1);
    expect(serviceMocks.submitClaudeAuthCode).toHaveBeenCalledWith("abc-123");
  });

  it("surfaces chat auth failures in the Claude Code row", async () => {
    appStore.claudeAuthFailure = {
      messageId: "assistant-1",
      error: "Failed to authenticate. API Error: 401 Invalid authentication credentials",
    };
    serviceMocks.getClaudeAuthStatus.mockResolvedValue({
      state: "signed_in",
      loggedIn: true,
      verified: false,
      authMethod: "oauth_token",
      apiProvider: "firstParty",
      message: null,
    });

    const container = await renderClaudePage();
    await act(async () => {
      await Promise.resolve();
    });

    expect(container.textContent).toContain("auth_status_last_failure");
    expect(container.textContent).toContain(
      "Invalid authentication credentials (401)",
    );
    expect(container.textContent).not.toContain("auth_status_signed_in");
  });

  it("does not persist unknown auth validation results as chat auth failures", async () => {
    serviceMocks.getClaudeAuthStatus
      .mockResolvedValueOnce({
        state: "signed_in",
        loggedIn: true,
        verified: false,
        authMethod: "oauth_token",
        apiProvider: "firstParty",
        message: null,
      })
      .mockResolvedValueOnce({
        state: "unknown",
        loggedIn: true,
        verified: false,
        authMethod: "oauth_token",
        apiProvider: "firstParty",
        message: "Claude Code auth validation timed out.",
      });

    const container = await renderClaudePage();
    await act(async () => {
      await Promise.resolve();
    });

    const refresh = container.querySelector<HTMLButtonElement>(
      'button[aria-label="auth_refresh_status"]',
    );
    expect(refresh).not.toBeNull();
    await act(async () => {
      refresh?.click();
      await Promise.resolve();
    });

    expect(serviceMocks.getClaudeAuthStatus).toHaveBeenCalledTimes(2);
    expect(serviceMocks.getClaudeAuthStatus).toHaveBeenLastCalledWith(true);
    expect(appStore.setClaudeAuthFailure).not.toHaveBeenCalled();
  });

  it("does not resolve a chat auth failure until sign-in validates", async () => {
    appStore.claudeAuthFailure = {
      messageId: "assistant-1",
      error: "Not logged in · Please run /login",
    };
    serviceMocks.getClaudeAuthStatus
      .mockResolvedValueOnce({
        state: "signed_in",
        loggedIn: true,
        verified: false,
        authMethod: "oauth_token",
        apiProvider: "firstParty",
        message: null,
      })
      .mockResolvedValueOnce({
        state: "signed_out",
        loggedIn: false,
        verified: false,
        authMethod: null,
        apiProvider: null,
        message: "Not logged in · Please run /login",
      });

    const container = await renderClaudePage();
    await act(async () => {
      await Promise.resolve();
    });

    const signIn = Array.from(container.querySelectorAll("button")).find((button) =>
      button.textContent?.includes("auth_reauthenticate"),
    );
    expect(signIn).not.toBeUndefined();
    await act(async () => {
      signIn?.click();
      await Promise.resolve();
    });
    await act(async () => {
      eventMocks.emit("auth://login-complete", { success: true, error: null });
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(serviceMocks.getClaudeAuthStatus).toHaveBeenLastCalledWith(true);
    expect(appStore.setResolvedClaudeAuthFailureMessageId).not.toHaveBeenCalledWith(
      "assistant-1",
    );
    expect(appStore.setResolvedClaudeAuthFailureMessageId).toHaveBeenCalledWith(null);
    expect(appStore.setClaudeAuthFailure).toHaveBeenCalledWith({
      messageId: "assistant-1",
      error: "Not logged in · Please run /login",
    });
  });
});
