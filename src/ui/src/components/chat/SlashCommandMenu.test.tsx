// @vitest-environment happy-dom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import "../../i18n";
import type { SlashCommand } from "../../services/tauri";
import { SlashCommandPicker } from "./SlashCommandPicker";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const commands: SlashCommand[] = [
  { name: "feedback", description: "Send feedback", source: "builtin" },
  { name: "config", description: "Open settings", source: "builtin", argument_hint: "[key]" },
  { name: "feature-wave", description: "Plan and build", source: "user" },
];

it("groups the names, marks what was typed and tells about the chosen one", () => {
  const box = document.body.appendChild(document.createElement("div"));
  const root = createRoot(box);
  const onSelect = vi.fn();
  const onHover = vi.fn();
  act(() =>
    root.render(
      <SlashCommandPicker
        id="slash"
        commands={commands}
        query="fe"
        selectedIndex={1}
        onSelect={onSelect}
        onHover={onHover}
        opensTerminal={({ name }) => name === "config"}
      />,
    ),
  );
  const groups = [...box.querySelectorAll('[role="group"]')];
  expect(groups.map((g) => g.getAttribute("aria-label"))).toEqual(["Commands", "Skills"]);
  const options = [...box.querySelectorAll<HTMLElement>('[role="option"]')];
  expect(options.map((o) => o.textContent)).toEqual(["feedback", "config", "feature-wave"]);
  expect([...box.querySelectorAll("strong")].map((s) => s.textContent)).toEqual(["fe", "fe"]);
  expect(options.map((o) => o.querySelector("svg") !== null)).toEqual([false, true, false]);
  expect(box.querySelector('#slash-1[aria-selected="true"]')).toBe(options[1]);
  expect(box.textContent).toContain("[key]Open settings");
  expect(box.textContent).not.toContain("Plan and build");
  act(() => options[2].dispatchEvent(new MouseEvent("mousemove", { bubbles: true })));
  expect(onHover).toHaveBeenCalledWith(2);
  act(() => options[2].click());
  expect(onSelect).toHaveBeenCalledWith(commands[2]);
  act(() => root.unmount());
});
