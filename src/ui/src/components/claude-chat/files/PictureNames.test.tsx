// @vitest-environment happy-dom
import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "../../../i18n";
import type { ClaudeChatEntry, ClaudePromptEntry } from "../../../types/claudeChat";
import { ClaudeProse } from "../ClaudeProse";
import { markedPictures } from "./pictureMarks";
import { PersonText, PictureNames } from "./PictureNames";
import { Pictures } from "./Pictures";

const load = vi.hoisted(() => vi.fn(async () => new Blob(["x"], { type: "image/png" })));
vi.mock("./pictureStore", () => ({ pictureOf: load }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const prompt = (id: string, numbers: (number | null)[]): ClaudePromptEntry => ({
  id,
  at_ms: 1,
  kind: "prompt",
  text: "",
  images: numbers.length,
  files: numbers.map((number, index) => ({
    index,
    name: `${id}-${index}.png`,
    kind: "image",
    media_type: "image/png",
    number,
  })),
  sender: null,
});

let box: HTMLElement;
let root: Root;
const show = (entries: ClaudeChatEntry[], children: ReactNode) =>
  act(async () =>
    root.render(
      <Pictures>
        <PictureNames sessionId="s1" entries={entries}>
          {children}
        </PictureNames>
      </Pictures>,
    ),
  );
const marks = () => [...box.querySelectorAll<HTMLElement>("[data-picture-mark]")];

beforeEach(() => {
  load.mockClear();
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});
afterEach(() => {
  act(() => root.unmount());
  box.remove();
});

it("knows a picture by its number, and none by a number that two have", () => {
  const entries = [prompt("a", [1, 2]), prompt("b", [2, null, 4])];
  expect(markedPictures(entries).map(({ number, file }) => [number, file.name])).toEqual([
    [1, "a-0.png"],
    [4, "b-2.png"],
  ]);
});

it("opens the picture that Claude names, and leaves code and unknown ones alone", async () => {
  await show(
    [prompt("a", [1]), prompt("b", [3])],
    <ClaudeProse content={"See [Image #3], not [Image #7] or `[Image #1]`."} />,
  );
  expect(box.textContent).toContain("See [Image #3], not [Image #7] or [Image #1].");
  expect(marks().map((mark) => mark.textContent)).toEqual(["[Image #3]"]);
  await act(async () => marks()[0].click());
  expect(document.querySelector('[role="dialog"]')).not.toBeNull();
  expect(load).toHaveBeenCalledWith("s1", "b", 0);
});

it("does the same in a person's words, with the keyboard", async () => {
  await show([prompt("a", [1])], <PersonText text="Like [Image #1], but [Image #2] is old" />);
  expect(box.textContent).toBe("Like [Image #1], but [Image #2] is old");
  await act(async () => {
    marks()[0].dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  });
  expect(document.querySelector('[role="dialog"]')).not.toBeNull();
});
