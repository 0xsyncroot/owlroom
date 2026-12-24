// @vitest-environment happy-dom

import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { DocumentsSettings as State } from "../../../services/tauri";

const DEFAULTS = ["cdn.jsdelivr.net", "cdnjs.cloudflare.com", "unpkg.com"];

const backend = vi.hoisted(() => ({
  state: null as unknown as State,
  getDocumentsSettings: vi.fn(),
  setDocumentsEnabled: vi.fn(),
  setDocumentsCdnAllowlist: vi.fn(),
}));

vi.mock("../../../services/tauri", () => ({
  getDocumentsSettings: backend.getDocumentsSettings,
  setDocumentsEnabled: backend.setDocumentsEnabled,
  setDocumentsCdnAllowlist: backend.setDocumentsCdnAllowlist,
}));

vi.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: (key: string, opts?: { host?: string }) => (opts?.host ? `${key}:${opts.host}` : key),
  }),
}));

import { DocumentsCdnSetting, DocumentsEnabledSetting } from "./DocumentsSettings";

(globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT =
  true;

const roots: Root[] = [];
const containers: HTMLElement[] = [];

async function render(node: ReactNode = <DocumentsCdnSetting />): Promise<HTMLElement> {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  roots.push(root);
  containers.push(container);
  await act(async () => {
    root.render(node);
  });
  return container;
}

function setState(patch: Partial<State> = {}) {
  backend.state = {
    enabled: true,
    available: true,
    unavailable_reason: null,
    cdn_allowlist: [...DEFAULTS],
    default_cdn_allowlist: [...DEFAULTS],
    claude_artifacts_mode: "prefer_documents",
    ...patch,
  };
}

async function type(input: HTMLInputElement, value: string) {
  await act(async () => {
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
    setter.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

async function submit(container: HTMLElement) {
  const form = container.querySelector("form") as HTMLFormElement;
  await act(async () => {
    form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    await Promise.resolve();
  });
}

beforeEach(() => {
  setState();
  backend.getDocumentsSettings.mockImplementation(() => Promise.resolve(backend.state));
  backend.setDocumentsEnabled.mockImplementation((enabled: boolean) => {
    backend.state = { ...backend.state, enabled };
    return Promise.resolve();
  });
  backend.setDocumentsCdnAllowlist.mockImplementation((hosts: string[]) => {
    backend.state = { ...backend.state, cdn_allowlist: hosts };
    return Promise.resolve(hosts);
  });
});

afterEach(async () => {
  for (const root of roots.splice(0).reverse()) {
    await act(async () => {
      root.unmount();
    });
  }
  for (const c of containers.splice(0)) c.remove();
  vi.clearAllMocks();
});

describe("DocumentsEnabledSetting", () => {
  it("saves the enable toggle through the core setter", async () => {
    const c = await render(<DocumentsEnabledSetting />);
    const toggle = c.querySelector('[role="switch"]') as HTMLButtonElement;
    await act(async () => {
      toggle.click();
      await Promise.resolve();
    });
    expect(backend.setDocumentsEnabled).toHaveBeenCalledWith(false);
  });

  it("disables the toggle with the reason where documents are unavailable", async () => {
    setState({ available: false, unavailable_reason: "platform" });
    const c = await render(<DocumentsEnabledSetting />);
    const toggle = c.querySelector('[role="switch"]') as HTMLButtonElement;
    expect(toggle.disabled).toBe(true);
    expect(c.textContent).toContain("documents_unavailable_platform");
  });

  it("resets to on, and says why when the core refuses", async () => {
    setState({ enabled: false });
    backend.setDocumentsEnabled.mockRejectedValueOnce("database is locked");
    const c = await render(<DocumentsEnabledSetting />);
    const reset = c.querySelector('button[aria-label="row_reset_aria"]') as HTMLButtonElement;
    await act(async () => reset.click());
    expect(backend.setDocumentsEnabled).toHaveBeenCalledWith(true);
    expect(c.querySelector('[role="alert"]')?.textContent).toBe("database is locked");
    expect(c.querySelector('[role="switch"]')?.getAttribute("aria-checked")).toBe("false");
  });

  it("shows why the setting could not be read", async () => {
    backend.getDocumentsSettings.mockRejectedValue("no database");
    const c = await render(<DocumentsEnabledSetting />);
    expect(c.textContent).toContain("no database");
  });
});

describe("DocumentsCdnSetting", () => {
  it("adds a valid host and removes one", async () => {
    const c = await render();
    await type(c.querySelector('input[type="text"]') as HTMLInputElement, "cdn.example.com");
    await submit(c);
    expect(backend.setDocumentsCdnAllowlist).toHaveBeenCalledWith([...DEFAULTS, "cdn.example.com"]);

    const remove = c.querySelector('button[aria-label="documents_cdn_remove:unpkg.com"]') as HTMLButtonElement;
    await act(async () => {
      remove.click();
      await Promise.resolve();
    });
    expect(backend.setDocumentsCdnAllowlist).toHaveBeenLastCalledWith([
      "cdn.jsdelivr.net",
      "cdnjs.cloudflare.com",
      "cdn.example.com",
    ]);
  });

  it.each(["https://cdn.example.com", "cdn.example.com:443", "CDN.example.com", "cdn.example.com/x"])(
    "never saves the invalid host %s and shows an inline error",
    async (bad) => {
      const c = await render();
      await type(c.querySelector('input[type="text"]') as HTMLInputElement, bad);
      await submit(c);
      expect(backend.setDocumentsCdnAllowlist).not.toHaveBeenCalled();
      expect(c.querySelector('[role="alert"]')?.textContent).toBe("documents_cdn_error_invalid");
    },
  );

  it("shows the core's message when it rejects a host the UI accepted", async () => {
    backend.setDocumentsCdnAllowlist.mockRejectedValueOnce("not a host name");
    const c = await render();
    await type(c.querySelector('input[type="text"]') as HTMLInputElement, "odd.example.com");
    await submit(c);
    expect(c.querySelector('[role="alert"]')?.textContent).toContain("not a host name");
  });

  it("restores the three defaults on reset", async () => {
    setState({ cdn_allowlist: ["only.example.com"] });
    const c = await render();
    const reset = c.querySelector('button[aria-label="row_reset_aria"]') as HTMLButtonElement;
    expect(reset).toBeTruthy();
    await act(async () => {
      reset.click();
      await Promise.resolve();
    });
    expect(backend.setDocumentsCdnAllowlist).toHaveBeenCalledWith(DEFAULTS);
  });
});
