// @vitest-environment happy-dom
import { act, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import type { ClaudeSignInStatus, SavedClaudeKey } from "../../services/tauri/claudeSignIn";
import { useAppStore } from "../../stores/useAppStore";
import { makeWorkspace } from "../sidebar/sidebarTreeFixtures";
import { useClaudeAuthLogin } from "../auth/claudeAuth";
import { cleanupUi, renderUi } from "../ui/test-render";
import { ClaudeSignInCard } from "./ClaudeSignInCard";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
  listeners: new Map<string, Set<(event: { payload: unknown }) => void>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: host.invoke,
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: (event: { payload: unknown }) => void) => {
    const all = host.listeners.get(name) ?? new Set();
    host.listeners.set(name, all.add(handler));
    return Promise.resolve(() => all.delete(handler));
  },
}));

const GATEWAY: SavedClaudeKey = {
  last4: "9Kd2",
  base_url: "https://gw.example.com",
  host: "gw.example.com",
  check: "accepted",
};

describe("ClaudeSignInCard", () => {
  let box: HTMLElement;
  let signedIn: boolean | null;
  /** What saving answers. */
  let reply: { outcome: string; host: string | null; status: ClaudeSignInStatus };
  let saves: () => Promise<unknown>;
  let loginStarts: () => Promise<unknown>;
  const onTerminal = vi.fn();

  const calls = (command: string) =>
    host.invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);
  const button = (name: string) => {
    const found = [...box.querySelectorAll("button")].find((b) => b.textContent?.trim() === name);
    if (!found) throw new Error(`no button ${name} in: ${box.textContent}`);
    return found;
  };
  const click = (name: string) => act(async () => button(name).click());
  const emit = (name: string, payload: unknown) =>
    act(async () => host.listeners.get(name)?.forEach((handler) => handler({ payload })));
  const link = () => box.querySelector<HTMLAnchorElement>("a")!;
  const input = (type: string) => box.querySelector<HTMLInputElement>(`input[type="${type}"]`)!;
  const type = (field: HTMLInputElement, text: string) =>
    act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(field, text);
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
  const show = async (saved: SavedClaudeKey | null = null, beside: ReactNode = null) => {
    useAppStore.setState({ claudeSignIn: { in_use: false, saved } });
    const card = <ClaudeSignInCard sessionId="s1" workspaceId="w1" onTerminal={onTerminal} />;
    box = (await renderUi(<>{card}{beside}</>)).container;
  };
  const isOver = () => useAppStore.getState().claudeSessionEnds.s1 === undefined;

  beforeEach(() => {
    signedIn = false;
    saves = async () => reply;
    loginStarts = async () => null;
    host.listeners.clear();
    onTerminal.mockClear();
    host.invoke.mockReset().mockImplementation(async (command) => {
      if (command === "is_claude_signed_in") return signedIn;
      if (command === "save_claude_api_key") return saves();
      if (command === "claude_auth_login") return loginStarts();
      if (command === "use_claude_api_key") return { in_use: true, saved: GATEWAY };
      return null;
    });
    useAppStore.setState({
      workspaces: [makeWorkspace("w1")],
      claudeSessionEnds: { s1: { kind: "signed-out", isRemote: false } },
      claudeLogin: null,
      claudeKeyUnchecked: {},
      claudeSignInChangedAt: 0,
    });
  });
  afterEach(cleanupUi);

  it("offers the subscription first, and signs in with it", async () => {
    await show();
    expect(box.querySelector('[role="group"]')?.getAttribute("aria-label")).toBe("Sign in to Claude");
    expect(box.querySelector('[aria-checked="true"]')?.textContent).toBe("Claude subscription");
    expect(box.querySelector("input")).toBeNull();

    await click("Sign in");
    expect(calls("claude_auth_login")).toHaveLength(1);
    expect(box.textContent).toContain("Finish in your browser. The session starts when you're signed in.");
    expect(document.activeElement).toBe(button("Cancel"));
    await emit("auth://login-progress", { stream: "stdout", line: "visit: https://claude.ai/oauth/x" });
    expect(link().textContent).toBe("Browser didn't open? Open the sign-in page");
    // Its address can be copied.
    expect(link().href).toBe("https://claude.ai/oauth/x");
    await act(async () => link().click());
    expect(calls("open_url")).toEqual([{ url: "https://claude.ai/oauth/x" }]);
    expect(box.querySelector("input")?.getAttribute("aria-label")).toBe("Paste browser code");
    await type(box.querySelector("input")!, " abc ");
    await click("Submit code");
    expect(calls("submit_claude_auth_code")).toEqual([{ code: "abc" }]);
  });

  it("goes back to the start after Cancel, and says so when a sign-in fails", async () => {
    await show();
    await click("Sign in");
    await click("Cancel");
    expect(calls("cancel_claude_auth_login")).toHaveLength(1);
    await emit("auth://login-complete", { success: false, error: "Sign-in cancelled." });
    expect(box.querySelector('[role="alert"]')).toBeNull();
    expect(document.activeElement).toBe(button("Sign in"));

    await click("Sign in");
    const error = "`claude auth login` exited with exit status: 1";
    await emit("auth://login-complete", { success: false, error });
    expect(box.querySelector('[role="alert"]')?.textContent).toBe("Couldn't finish the sign-in. Try again.");
  });

  it("shows a sign-in that began elsewhere", async () => {
    useAppStore.setState({ claudeLogin: { manualUrl: "https://claude.ai/oauth/x" } });
    await show();
    expect(button("Cancel")).toBeDefined();
    expect(link().textContent).toBe("Browser didn't open? Open the sign-in page");
  });

  it("takes part in a sign-in that begins in Settings while it waits behind them", async () => {
    await show();
    const login = (manualUrl: string | null) =>
      act(async () => useAppStore.getState().setClaudeLogin({ manualUrl }));
    await login(null);
    expect(button("Cancel")).toBeDefined();
    await login("https://claude.ai/oauth/x");
    expect(link().textContent).toBe("Browser didn't open? Open the sign-in page");
    await act(async () => useAppStore.getState().setClaudeLogin(null));
    await emit("auth://login-complete", { success: false, error: "Sign-in cancelled." });
    expect(button("Sign in")).toBeDefined();
    expect(box.querySelector('[role="alert"]')).toBeNull();
  });

  it("does not wait for one from Settings that could not start", async () => {
    const Settings = () => {
      const { authState, startAuthLogin } = useClaudeAuthLogin();
      return <button onClick={() => void startAuthLogin()}>In Settings: {authState.status}</button>;
    };
    await show(null, <Settings />);
    let refuse = (_: string) => {};
    loginStarts = () => new Promise((_, reject) => (refuse = reject));
    await click("In Settings: idle");
    expect(button("Cancel")).toBeDefined();
    await act(async () => refuse("A sign-in flow is already in progress."));
    expect(button("Sign in")).toBeDefined();
    expect(button("In Settings: error")).toBeDefined();
    // The one that is in progress is of another account.
    await emit("auth://login-complete", { success: false, error: "Sign-in cancelled by the other" });
    expect(box.querySelector('[role="alert"]')).toBeNull();
  });

  it("keeps what was typed after a look at the other way", async () => {
    await show();
    await click("API key");
    await type(input("password"), "gw-demo-9Kd2");
    await type(input("text"), "https://gw.example.com");
    await click("Claude subscription");
    expect(button("Sign in")).toBeDefined();
    expect(input("password").closest("[hidden]")).not.toBeNull();
    await click("API key");
    expect(input("password").closest("[hidden]")).toBeNull();
    expect([input("password").value, input("text").value]).toEqual(["gw-demo-9Kd2", "https://gw.example.com"]);
  });

  it("leaves the choice alone while a key is checked", async () => {
    await show();
    await click("API key");
    await type(input("password"), "gw-demo-9Kd2");
    let answer = (_: unknown) => {};
    saves = () => new Promise((done) => (answer = done));
    await click("Save and start");
    expect(box.querySelector('[role="status"]')?.textContent).toBe("Checking the key…");
    const others = () => [button("Claude subscription").disabled, button("Use the terminal instead").disabled];
    expect(others()).toEqual([true, true]);
    await act(async () => answer({ outcome: "refused", host: "gw.example.com", status: { in_use: false, saved: null } }));
    expect(others()).toEqual([false, false]);
  });

  it("goes back to the button when the key could not be kept", async () => {
    await show();
    await click("API key");
    await type(input("password"), "gw-demo-9Kd2");
    saves = () => Promise.reject("No space left on device");
    await click("Save and start");
    expect(box.querySelector('[role="alert"]')?.textContent).toBe("No space left on device");
    expect(document.activeElement).toBe(button("Save and start"));
  });

  it("saves a key with its address and starts with it", async () => {
    await show();
    await click("API key");
    const [key, url] = [input("password"), input("text")];
    // The arrows in the switch go on working.
    expect(document.activeElement).not.toBe(key);
    await type(key, "gw-demo-9Kd2");
    await type(url, "https://gw.example.com/v1");
    reply = { outcome: "saved", host: "gw.example.com", status: { in_use: true, saved: GATEWAY } };
    await click("Save and start");
    expect(calls("save_claude_api_key")).toEqual([
      { key: "gw-demo-9Kd2", baseUrl: "https://gw.example.com/v1", turnOn: true },
    ]);
    expect(isOver()).toBe(true);
    expect(useAppStore.getState().claudeKeyUnchecked).toEqual({});
  });

  it("remembers that a key could not be checked", async () => {
    await show();
    await click("API key");
    const saved = { ...GATEWAY, check: "unchecked" as const };
    reply = { outcome: "saved", host: "gw.example.com", status: { in_use: true, saved } };
    await click("Save and start");
    const unchecked = () => useAppStore.getState().claudeKeyUnchecked;
    expect(unchecked()).toEqual({ s1: "gw.example.com" });
    // The event about the same change can come after the answer.
    await act(async () => useAppStore.getState().setClaudeSignIn(reply.status));
    expect(unchecked()).toEqual({ s1: "gw.example.com" });
    const checked = { in_use: true, saved: GATEWAY };
    await act(async () => useAppStore.getState().setClaudeSignIn(checked));
    expect(unchecked()).toEqual({});
  });

  it("says what is wrong at the field, keeps what was typed and starts nothing", async () => {
    await show();
    await click("API key");
    const wrong = async (outcome: string, text: string, field: HTMLInputElement) => {
      reply = { outcome, host: "api.anthropic.com", status: { in_use: false, saved: null } };
      await click("Save and start");
      const alert = box.querySelector('[role="alert"]');
      expect(alert?.textContent).toBe(text);
      expect(document.activeElement).toBe(field);
      expect(field.getAttribute("aria-invalid")).toBe("true");
      const described = document.getElementById(field.getAttribute("aria-describedby")!);
      expect(described?.contains(alert)).toBe(true);
    };
    const [key, url] = [input("password"), input("text")];
    await wrong("empty_key", "Enter an API key.", key);
    await type(key, "sk-ant-x");
    await wrong(
      "refused",
      "api.anthropic.com refused this key. Check the key. If it is for a gateway, add its base URL.",
      key,
    );
    await type(url, "gw.example.com");
    await wrong("bad_url", "Start the address with http:// or https://.", url);
    await type(url, "http://gw example.com");
    await wrong("bad_url", "This address can't be right. Check it for spaces and typing errors.", url);
    await type(url, "gw.example.com");
    await wrong("refused", "api.anthropic.com refused this key. Check the key and the base URL.", key);
    expect([key.value, url.value]).toEqual(["sk-ant-x", "gw.example.com"]);
    await type(url, "http://gw.example.com");
    expect(box.textContent).toContain("Warning: this address is not encrypted.");
    expect(isOver()).toBe(false);
  });

  it("offers a saved key that is not in use", async () => {
    await show(GATEWAY);
    await click("API key");
    expect(box.textContent).toContain("The key ending in 9Kd2 for gw.example.com is saved on this machine.");
    await click("Enter another key");
    expect(document.activeElement).toBe(input("password"));
    expect(input("text").value).toBe("https://gw.example.com");
    await type(input("text"), "https://new.example.com");
    expect(box.textContent).toContain("Open sessions that use the old address stop working");
    await click("Cancel");
    expect(document.activeElement).toBe(button("Enter another key"));
    await click("Use this key");
    expect(calls("use_claude_api_key")).toEqual([{ on: true }]);
    expect(isOver()).toBe(true);
  });

  it("asks again when the window comes back, but does not wake a workspace", async () => {
    await show();
    expect(calls("is_claude_signed_in")).toEqual([{ chatSessionId: "s1" }]);
    signedIn = null;
    await act(async () => window.dispatchEvent(new Event("focus")));
    expect(isOver()).toBe(false);
    signedIn = true;
    await act(async () => window.dispatchEvent(new Event("focus")));
    expect(isOver()).toBe(true);
    await cleanupUi();

    host.invoke.mockClear();
    useAppStore.setState({ workspaces: [{ ...makeWorkspace("w1"), sleeping: true }] });
    await show();
    await act(async () => window.dispatchEvent(new Event("focus")));
    expect(calls("is_claude_signed_in")).toEqual([]);
  });

  it("leaves the sign-in to the terminal", async () => {
    await show();
    await click("Use the terminal instead");
    expect(calls("use_claude_terminal")).toEqual([{ chatSessionId: "s1" }]);
    expect(onTerminal).toHaveBeenCalledTimes(1);
  });
});
