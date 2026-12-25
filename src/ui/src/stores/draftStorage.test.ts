// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from "vitest";
import { savedDrafts } from "./draftStorage";

describe("savedDrafts", () => {
  beforeEach(() => localStorage.clear());

  it("finds what was being written before the app was called Owlroom", () => {
    expect(savedDrafts()).toEqual({});
    localStorage.setItem("claudette.chatDrafts", '{"s1":"old text"}');
    expect(savedDrafts()).toEqual({ s1: "old text" });
    localStorage.setItem("owlroom.chatDrafts", '{"s1":"new text"}');
    expect(savedDrafts()).toEqual({ s1: "new text" });
  });
});
