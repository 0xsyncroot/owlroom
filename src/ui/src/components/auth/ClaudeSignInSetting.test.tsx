// @vitest-environment happy-dom
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../i18n";
import type { ClaudeSignInStatus, SavedClaudeKey } from "../../services/tauri/claudeSignIn";
import { useAppStore } from "../../stores/useAppStore";
import { cleanupUi, renderUi } from "../ui/test-render";
import { API_KEY_SETTINGS_FOCUS } from "./claudeAuth";
import { ClaudeSignInSetting } from "./ClaudeSignInSetting";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: host.invoke,
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const GATEWAY: SavedClaudeKey = {
  last4: "9Kd2",
  base_url: "https://gw.example.com",
  host: "gw.example.com",
  check: "accepted",
};
const signedOut = {
  state: "signed_out", loggedIn: false, verified: false, authMethod: null, apiProvider: null, message: null,
};

describe("ClaudeSignInSetting", () => {
  let box: HTMLElement;
  let status: ClaudeSignInStatus;
  let signedIn: boolean | null;

  const calls = (command: string) =>
    host.invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);
  const button = (name: string) => {
    const found = [...box.querySelectorAll("button")].find((b) => b.textContent?.trim() === name);
    if (!found) throw new Error(`no button ${name} in: ${box.textContent}`);
    return found;
  };
  const click = (name: string) => act(async () => button(name).click());
  const chosen = () => box.querySelector('[aria-checked="true"]');
  const key = () => box.querySelector<HTMLInputElement>('input[type="password"]');
  const show = async (next: ClaudeSignInStatus, focus: string | null = null, inFile = next) => {
    status = inFile;
    useAppStore.setState({ claudeSignIn: next, settingsFocus: focus });
    box = (await renderUi(<ClaudeSignInSetting />)).container;
  };

  beforeEach(() => {
    signedIn = true;
    host.invoke.mockReset().mockImplementation(async (command, args) => {
      if (command === "is_claude_signed_in") return signedIn;
      if (command === "get_claude_sign_in") return status;
      if (command === "get_claude_auth_status") return signedOut;
      if (command === "use_claude_api_key") return (status = { ...status, in_use: args?.on === true });
      if (command === "remove_claude_api_key") return (status = { in_use: false, saved: null });
      if (command === "save_claude_api_key") {
        status = { in_use: status.in_use || args?.turnOn === true, saved: GATEWAY };
        return { outcome: "saved", host: "gw.example.com", status };
      }
      return null;
    });
    useAppStore.setState({ claudeLogin: null, claudeAuthFailure: null, claudeSignInChangedAt: 0 });
  });
  afterEach(cleanupUi);

  it("says which way new sessions really take", async () => {
    await show({ in_use: false, saved: null });
    expect(box.textContent).toContain("In use: Claude Code sign-in");
    signedIn = false;
    await act(async () => window.dispatchEvent(new Event("focus")));
    expect(box.textContent).toContain("Claude Code is not signed in. New sessions will ask you to sign in.");
    signedIn = null;
    await act(async () => window.dispatchEvent(new Event("focus")));
    expect(box.textContent).toContain("Couldn't check the Claude Code sign-in.");
    // The row that was there before stays.
    expect(box.textContent).toContain("Uses your Claude Code CLI sign-in.");
  });

  it("shows what the file says, also when it was damaged meanwhile", async () => {
    await show({ in_use: true, saved: GATEWAY }, null, { in_use: false, saved: null });
    expect(box.textContent).not.toContain("9Kd2");
    expect(box.textContent).toContain("In use: Claude Code sign-in");
  });

  it("changes nothing until a first key is saved", async () => {
    await show({ in_use: false, saved: null });
    await click("API key");
    expect(chosen()?.textContent).toBe("API key");
    expect(calls("use_claude_api_key")).toEqual([]);
    expect(box.textContent).toContain("Not in use until you save it.");
    await click("Claude Code sign-in");
    expect(key()).toBeNull();

    await click("API key");
    await click("Save");
    expect(calls("save_claude_api_key")).toEqual([{ key: "", baseUrl: "", turnOn: true }]);
    expect(box.textContent).toContain("In use: API key ending in 9Kd2");
    expect(document.activeElement).toBe(chosen());
  });

  it("lets nobody choose while a first key is checked", async () => {
    await show({ in_use: false, saved: null });
    await click("API key");
    let answer: (reply: unknown) => void = () => {};
    const asked = new Promise((resolve) => (answer = resolve));
    const others = host.invoke.getMockImplementation()!;
    host.invoke.mockImplementation((command, args) =>
      command === "save_claude_api_key" ? asked : others(command, args),
    );
    await click("Save");
    expect(button("Claude Code sign-in").disabled).toBe(true);
    const reply = { outcome: "refused", host: "gw.example.com", status: { in_use: false, saved: null } };
    await act(async () => answer(reply));
    expect(button("Claude Code sign-in").disabled).toBe(false);
  });

  it("switches at once with a saved key", async () => {
    await show({ in_use: true, saved: GATEWAY });
    expect(box.textContent).toContain("Ends in 9Kd2 · gw.example.com");
    expect(box.textContent).toContain("In use. Accepted when you saved it.");
    expect(box.textContent).toContain("Usage is billed to this key");
    await click("Claude Code sign-in");
    expect(calls("use_claude_api_key")).toEqual([{ on: false }]);
    expect(box.textContent).toContain("Saved, not in use.");
    expect(box.textContent).not.toContain("Usage is billed to this key");
    await click("API key");
    expect(calls("use_claude_api_key")).toHaveLength(2);
    expect(chosen()?.textContent).toBe("API key");
  });

  it("shows nothing of a short key", async () => {
    await show({ in_use: true, saved: { ...GATEWAY, last4: null, check: "unchecked" } });
    expect(box.textContent).toContain("Saved · gw.example.com");
    expect(box.textContent).toContain("In use. Owlroom couldn't check this key.");
    expect(box.textContent).not.toContain("ending in");
  });

  it("changes a key without changing the way in use", async () => {
    await show({ in_use: false, saved: GATEWAY });
    await click("Change key");
    expect(document.activeElement).toBe(key());
    expect(box.querySelector<HTMLInputElement>('input[type="text"]')?.value).toBe("https://gw.example.com");
    expect(box.textContent).toContain("The key ending in 9Kd2 stays until you save a new one.");
    await click("Cancel");
    expect(document.activeElement).toBe(button("Change key"));
    await click("Change key");
    await click("Save");
    expect(calls("save_claude_api_key")).toEqual([
      { key: "", baseUrl: "https://gw.example.com", turnOn: false },
    ]);
    expect(document.activeElement).toBe(button("Change key"));
    expect(box.textContent).toContain("Saved, not in use.");
  });

  it("asks before it removes a key, and says what follows", async () => {
    await show({ in_use: true, saved: GATEWAY });
    await click("Remove key");
    expect(box.textContent).toContain("Claude sessions use your Claude Code sign-in instead.");
    expect(document.activeElement).toBe(button("Cancel"));
    await click("Cancel");
    expect(document.activeElement).toBe(button("Remove key"));
    expect(calls("remove_claude_api_key")).toEqual([]);

    signedIn = false;
    await act(async () => window.dispatchEvent(new Event("focus")));
    await click("Remove key");
    expect(box.textContent).toContain("You need to sign in again before Claude can work.");
    await click("Remove key");
    expect(calls("remove_claude_api_key")).toHaveLength(1);
    expect(chosen()?.textContent).toBe("Claude Code sign-in");
    expect(document.activeElement).toBe(chosen());
  });

  it("opens the form for who comes from a session", async () => {
    await show({ in_use: true, saved: GATEWAY }, API_KEY_SETTINGS_FOCUS);
    expect(document.activeElement).toBe(key());
    expect(useAppStore.getState().settingsFocus).toBeNull();
    await cleanupUi();
    await show({ in_use: false, saved: null }, API_KEY_SETTINGS_FOCUS);
    expect(document.activeElement).toBe(key());
  });
});
