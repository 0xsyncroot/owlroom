import { beforeEach, describe, expect, it } from "vitest";
import { useAppStore } from "../../stores/useAppStore";
import { giveBack, openBox, startMessage } from "./draftBox";

describe("the message box", () => {
  beforeEach(() => useAppStore.setState({ chatDrafts: {} }));

  it("gets what comes back in front, and a new start at the end", () => {
    let text = "written";
    const close = openBox("s1", (change) => (text = change(text)));
    giveBack("s1", "back");
    startMessage("s1", "Change this: ");
    expect(text).toBe("back\n\nwritten\n\nChange this: ");
    close();
    startMessage("s1", "later");
    expect(text).not.toContain("later");
    expect(useAppStore.getState().chatDrafts.s1).toBe("later");
  });

  it("goes without taking the next one away", () => {
    let text = "";
    const write = (change: (now: string) => string) => (text = change(text));
    const first = openBox("s1", write);
    openBox("s1", write);
    first();
    startMessage("s1", "here");
    expect(text).toBe("here");
  });
});
