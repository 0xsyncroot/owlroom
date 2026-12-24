// @vitest-environment happy-dom
//
// happy-dom lays nothing out, so a name that wraps out of its row looks fine
// to it. This one draws the real rows with the real CSS in Chromium. It is
// skipped where Playwright has no browser.

import { existsSync, readdirSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { chromium, type Browser } from "@playwright/test";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => null) }));

import { useAppStore } from "../../stores/useAppStore";
import { cleanupUi, renderUi } from "../ui/test-render";
import type { ChatSession } from "../../types/chat";
import { makeWorkspace } from "./sidebarTreeFixtures";
import { WorkspaceRow } from "./WorkspaceRow";

const CSS = [
  join(__dirname, "../../styles/theme.css"),
  join(__dirname, "Sidebar.module.css"),
].map((file) => readFileSync(file, "utf8"));

const SESSION: ChatSession = {
  id: "a-1",
  workspace_id: "a",
  session_id: null,
  name: "Rebuild the checkout form for returning customers",
  name_edited: false,
  turn_count: 0,
  sort_order: 0,
  status: "Active",
  created_at: "2026-01-01T00:00:00Z",
  archived_at: null,
  cli_invocation: null,
  agent_status: "Idle",
  needs_attention: false,
  attention_kind: null,
};

/** The one that belongs to this Playwright, or another one that is there. */
function findBrowser(): string | null {
  if (existsSync(chromium.executablePath())) return chromium.executablePath();
  const cache = process.env.PLAYWRIGHT_BROWSERS_PATH ?? join(homedir(), ".cache/ms-playwright");
  if (!existsSync(cache)) return null;
  return (
    readdirSync(cache)
      .filter((name) => name.startsWith("chromium_headless_shell-"))
      .map((name) => join(cache, name, "chrome-headless-shell-linux64/chrome-headless-shell"))
      .reverse()
      .find(existsSync) ?? null
  );
}

const executablePath = findBrowser();

describe.skipIf(!executablePath)("a session's row in Chromium", () => {
  let browser: Browser;
  beforeAll(async () => {
    browser = await chromium.launch({ executablePath: executablePath! });
  }, 60_000);
  afterAll(async () => {
    await browser?.close();
    cleanupUi();
  });

  async function measure(sidebarShowBranch: boolean, width: number) {
    const ws = makeWorkspace("a", { name: "wobbly-columbine", branch_name: "mai/wobbly-columbine" });
    useAppStore.setState({
      workspaces: [ws],
      sessionsByWorkspace: { a: [SESSION] },
      sidebarShowBranch,
    });
    const { container } = await renderUi(
      <WorkspaceRow
        workspaceId="a"
        selected={false}
        dragEnabled={false}
        isDragging={false}
        dropPlacement={null}
        actions={{ onPointer: () => {}, justDragged: () => false }}
      />,
    );
    // CSS modules get hashed names here; the browser gets the file as written.
    const html = container.innerHTML.replace(/class="([^"]*)"/g, (_, names: string) =>
      `class="${names.replace(/\b_([A-Za-z]\w*?)_\w+(?=\s|$)/g, "$1")}"`,
    );
    const page = await browser.newPage();
    await page.setContent(
      `<style>${CSS.join("\n")}</style><div style="width:${width}px;font:13px/1.5 sans-serif">${html}</div>`,
    );
    const found = await page.evaluate(() => {
      const row = document.querySelector(".wsItem")!.getBoundingClientRect();
      const box = (el: Element) => {
        const range = document.createRange();
        range.selectNodeContents(el);
        const text = range.getBoundingClientRect();
        const hit = document.elementFromPoint(text.left + 3, text.top + text.height / 2);
        return { inside: text.top >= row.top && text.bottom <= row.bottom, seen: !!hit && el.contains(hit) };
      };
      const branch = document.querySelector(".wsBranch");
      return {
        height: Math.round(row.height),
        name: box(document.querySelector(".wsName")!),
        branch: branch && box(branch),
      };
    });
    await page.close();
    cleanupUi();
    return found;
  }

  const shown = { inside: true, seen: true };

  it.each([180, 240, 400])("is one line with the name in it, %i px wide", async (width) => {
    expect(await measure(false, width)).toEqual({ height: 32, name: shown, branch: null });
  }, 30_000);

  it.each([180, 240, 400])("grows for the branch line and keeps the name, %i px wide", async (width) => {
    expect(await measure(true, width)).toEqual({ height: 44, name: shown, branch: shown });
  }, 30_000);
});
