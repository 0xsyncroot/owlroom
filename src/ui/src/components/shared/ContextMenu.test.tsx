// @vitest-environment happy-dom

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ContextMenu, type ContextMenuItem } from "./ContextMenu";

(globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean })
  .IS_REACT_ACT_ENVIRONMENT = true;

const roots: Root[] = [];

function mount(items: ContextMenuItem[], onClose = vi.fn()) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  roots.push(root);
  act(() => {
    root.render(
      <ContextMenu x={20} y={20} items={items} onClose={onClose} />,
    );
  });
  return { onClose };
}

/** All `[role="menu"]` boxes currently in the portal (parent + submenu). */
function menus(): HTMLElement[] {
  return Array.from(document.querySelectorAll('[role="menu"]'));
}

function menuItems(scope: ParentNode = document): HTMLButtonElement[] {
  return Array.from(scope.querySelectorAll('[role="menuitem"]'));
}

afterEach(() => {
  act(() => {
    roots.forEach((r) => r.unmount());
  });
  roots.length = 0;
  document.body.innerHTML = "";
});

describe("ContextMenu", () => {
  it("names a group of items for a screen reader, and only that one", () => {
    mount([
      { type: "header", label: "Agent", group: true },
      { label: "Claude", onSelect: vi.fn() },
      { label: "Codex", onSelect: vi.fn() },
      { type: "header", label: "Model" },
      { label: "Opus", onSelect: vi.fn() },
    ]);
    const groups = [...document.querySelectorAll('[role="group"]')];
    expect(groups.map((g) => g.getAttribute("aria-label"))).toEqual(["Agent"]);
    expect(menuItems(groups[0]).map((b) => b.textContent)).toEqual(["Claude", "Codex"]);
    expect(menuItems().map((b) => b.textContent)).toEqual(["Claude", "Codex", "Opus"]);
  });

  it("renders interactive items and skips separators", () => {
    mount([
      { label: "Open", onSelect: vi.fn() },
      { type: "separator" },
      { label: "Delete", onSelect: vi.fn(), variant: "danger" },
    ]);
    const items = menuItems();
    expect(items.map((b) => b.textContent)).toEqual(["Open", "Delete"]);
    expect(document.querySelectorAll('[role="separator"]')).toHaveLength(1);
  });

  it("invokes onSelect and closes on click", async () => {
    const onSelect = vi.fn();
    const { onClose } = mount([{ label: "Open", onSelect }]);
    await act(async () => {
      menuItems()[0].click();
    });
    expect(onSelect).toHaveBeenCalledOnce();
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("renders a header as non-interactive and skipped by menuitem queries", () => {
    mount([
      { type: "header", label: "Claude Code" },
      { label: "Opus 4.7", onSelect: vi.fn() },
    ]);
    const header = document.querySelector('[role="presentation"]');
    expect(header?.textContent).toBe("Claude Code");
    // The header must NOT be a menuitem — keyboard / hover nav skips it.
    expect(menuItems().map((b) => b.textContent)).toEqual(["Opus 4.7"]);
  });

  it("opens a submenu on click and renders its children in a second menu box", async () => {
    const onSelect = vi.fn();
    mount([
      { label: "Open", onSelect: vi.fn() },
      {
        type: "submenu",
        label: "Send to new workspace",
        children: [
          { type: "header", label: "Claude Code" },
          { label: "Opus 4.7", onSelect },
        ],
      },
    ]);
    // Only the parent menu is mounted initially.
    expect(menus()).toHaveLength(1);

    const submenuParent = menuItems().find(
      (b) => b.textContent === "Send to new workspace",
    );
    expect(submenuParent).toBeTruthy();
    expect(submenuParent?.getAttribute("aria-haspopup")).toBe("menu");

    await act(async () => {
      submenuParent?.click();
    });

    // The submenu is a second `[role="menu"]` box in the same portal.
    expect(menus()).toHaveLength(2);
    const submenuLabels = menuItems(menus()[1]).map((b) => b.textContent);
    expect(submenuLabels).toEqual(["Opus 4.7"]);
    // The submenu's header renders too.
    expect(
      menus()[1].querySelector('[role="presentation"]')?.textContent,
    ).toBe("Claude Code");
  });

  it("runs a submenu child's onSelect and closes the whole menu", async () => {
    const onSelect = vi.fn();
    const { onClose } = mount([
      {
        type: "submenu",
        label: "Send to new workspace",
        children: [{ label: "Opus 4.7", onSelect }],
      },
    ]);
    await act(async () => {
      menuItems()
        .find((b) => b.textContent === "Send to new workspace")
        ?.click();
    });
    await act(async () => {
      menuItems(menus()[1])[0].click();
    });
    expect(onSelect).toHaveBeenCalledOnce();
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("closes the submenu, then the menu, on successive Escape presses", async () => {
    const { onClose } = mount([
      {
        type: "submenu",
        label: "Send to new workspace",
        children: [{ label: "Opus 4.7", onSelect: vi.fn() }],
      },
    ]);
    await act(async () => {
      menuItems()
        .find((b) => b.textContent === "Send to new workspace")
        ?.click();
    });
    expect(menus()).toHaveLength(2);

    // First Escape collapses the submenu only.
    await act(async () => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    });
    expect(menus()).toHaveLength(1);
    expect(onClose).not.toHaveBeenCalled();

    // Second Escape closes the whole menu.
    await act(async () => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    });
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("disables a disabled item so its onSelect never fires", async () => {
    const onSelect = vi.fn();
    mount([{ label: "Open", onSelect, disabled: true }]);
    await act(async () => {
      menuItems()[0].click();
    });
    expect(onSelect).not.toHaveBeenCalled();
  });
});

describe("ContextMenu keyboard", () => {
  const press = (key: string) =>
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    });
  const focused = () => document.activeElement?.textContent;
  const item = (label: string, extra: Partial<Extract<ContextMenuItem, { type?: "item" }>> = {}): ContextMenuItem => ({
    label,
    onSelect: vi.fn(),
    ...extra,
  });

  it("walks the items with the arrows, skipping what can't be chosen", () => {
    mount([item("Open"), { type: "separator" }, item("Share", { disabled: true }), item("Stop")]);
    press("ArrowDown");
    expect(focused()).toBe("Open");
    press("ArrowDown");
    expect(focused()).toBe("Stop");
    press("ArrowDown");
    expect(focused()).toBe("Open");
    press("ArrowUp");
    expect(focused()).toBe("Stop");
    press("Home");
    expect(focused()).toBe("Open");
    press("End");
    expect(focused()).toBe("Stop");
  });

  it("goes into a submenu and back", () => {
    mount([item("Open"), { type: "submenu", label: "Send to", children: [item("One"), item("Two")] }]);
    press("End");
    press("ArrowRight");
    expect(focused()).toBe("One");
    press("ArrowDown");
    expect(focused()).toBe("Two");
    press("ArrowLeft");
    expect(focused()).toBe("Send to");
  });

  it("gives the focus back when it closes, unless an item took it elsewhere", () => {
    const opener = document.body.appendChild(document.createElement("button"));
    const other = document.body.appendChild(document.createElement("input"));
    opener.focus();
    mount([item("Open")]);
    press("ArrowDown");
    act(() => roots.pop()?.unmount());
    expect(document.activeElement).toBe(opener);

    mount([item("Rename")]);
    press("ArrowDown");
    other.focus();
    act(() => roots.pop()?.unmount());
    expect(document.activeElement).toBe(other);
  });
});

describe("ContextMenu: second lines and direction", () => {
  it("shows the quiet second line of an item and the value of a submenu", () => {
    mount([
      { label: "Rewind…", description: "Opens Claude Code's own rewind", onSelect: vi.fn() },
      { type: "submenu", label: "Permission mode", value: "Auto", children: [] },
    ]);
    const [first, second] = menuItems();
    expect(first.textContent).toBe("Rewind…Opens Claude Code's own rewind");
    expect(second.textContent).toBe("Permission modeAuto");
  });

  it("opens upwards from its lower edge", () => {
    const container = document.body.appendChild(document.createElement("div"));
    const root = createRoot(container);
    roots.push(root);
    const size = vi
      .spyOn(HTMLElement.prototype, "getBoundingClientRect")
      .mockReturnValue({ width: 200, height: 100 } as DOMRect);
    act(() =>
      root.render(
        <ContextMenu x={20} y={300} above items={[{ label: "A", onSelect: vi.fn() }]} onClose={vi.fn()} />,
      ),
    );
    expect(menus()[0].style.top).toBe("200px");
    size.mockRestore();
  });
});
