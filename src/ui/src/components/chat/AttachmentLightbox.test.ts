import { describe, it, expect } from "vitest";
import {
  isBackdropDismiss,
  needsSvgFallbackSize,
  nextFocusTarget,
} from "./AttachmentLightbox";

// The lightbox component is thin DOM wiring around two pure decisions:
// should a mousedown close the overlay, and where should focus go on Tab.
// Both are unit-tested here without a jsdom harness — following the same
// convention as AttachmentContextMenu.test.ts.

describe("isBackdropDismiss", () => {
  it("returns true when the target is the backdrop element itself", () => {
    const backdrop = {} as HTMLElement;
    expect(isBackdropDismiss(backdrop, backdrop)).toBe(true);
  });

  it("returns false for clicks on descendants of the backdrop", () => {
    const backdrop = {} as HTMLElement;
    const inner = {} as HTMLElement;
    expect(isBackdropDismiss(inner, backdrop)).toBe(false);
  });

  it("returns false when backdrop ref is null", () => {
    expect(isBackdropDismiss({} as HTMLElement, null)).toBe(false);
  });

  it("returns false when target is null", () => {
    expect(isBackdropDismiss(null, {} as HTMLElement)).toBe(false);
  });
});

describe("nextFocusTarget", () => {
  const [copy, zoom, close] = ["copy", "zoom", "close"].map((id) => ({ id }) as unknown as HTMLElement);
  const all = [copy, zoom, close];

  it("Tab goes through the buttons and round again", () => {
    expect(nextFocusTarget(copy, false, all)).toBe(zoom);
    expect(nextFocusTarget(close, false, all)).toBe(copy);
  });

  it("Shift+Tab goes back", () => {
    expect(nextFocusTarget(zoom, true, all)).toBe(copy);
    expect(nextFocusTarget(copy, true, all)).toBe(close);
  });

  it("from outside the trap both pull the focus in", () => {
    expect(nextFocusTarget(null, false, all)).toBe(copy);
    expect(nextFocusTarget({} as HTMLElement, true, all)).toBe(copy);
    expect(nextFocusTarget(null, false, [])).toBeNull();
  });
});

describe("needsSvgFallbackSize", () => {
  // SVGs with only a viewBox (no width/height attributes on <svg>) have no
  // intrinsic pixel dimensions when loaded through <img>, so the lightbox
  // collapses to 0×0. Other image types always carry intrinsic pixel
  // dimensions, so they don't need the fallback. See issue 432.

  it("returns true for image/svg+xml", () => {
    expect(needsSvgFallbackSize("image/svg+xml")).toBe(true);
  });

  it("returns false for raster image types", () => {
    expect(needsSvgFallbackSize("image/png")).toBe(false);
    expect(needsSvgFallbackSize("image/jpeg")).toBe(false);
    expect(needsSvgFallbackSize("image/gif")).toBe(false);
    expect(needsSvgFallbackSize("image/webp")).toBe(false);
  });

  it("returns false for non-image types", () => {
    expect(needsSvgFallbackSize("application/pdf")).toBe(false);
    expect(needsSvgFallbackSize("text/plain")).toBe(false);
  });
});
