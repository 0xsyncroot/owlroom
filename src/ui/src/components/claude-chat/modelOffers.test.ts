import { describe, expect, it } from "vitest";
import "../../i18n";
import type { ModelOffer } from "../../types/sessionOffers";
import { effortFor, effortLabel, offerOf } from "./modelOffers";

const offer = (id: string, efforts: string[] = []): ModelOffer => ({
  value: id,
  id,
  name: id,
  description: null,
  is_default: false,
  older: false,
  efforts,
});

describe("the offer behind a model", () => {
  const long = offer("claude-opus-5-6[1m]");
  const opus = offer("claude-opus-5-6");
  const haiku = offer("claude-haiku-4-5-20251001");
  const neon = offer("gemini-4-neon", ["low", "high"]);
  const all = [long, opus, haiku, neon];

  it("is the exact one before one that only looks like it", () => {
    expect(offerOf(all, "claude-opus-5-6")).toBe(opus);
    expect(offerOf(all, "claude-opus-5-6[1m]")).toBe(long);
    expect(offerOf([opus], "claude-opus-5-6[1m]")).toBe(opus);
    expect(offerOf(all, "claude-haiku-4-5")).toBe(haiku);
    expect(offerOf(all, "gemini-4-neon-high")).toBe(neon);
  });

  it("is never one of another version", () => {
    expect(offerOf(all, "claude-opus-5-5")).toBeUndefined();
    expect(offerOf(all, null)).toBeUndefined();
  });
});

describe("how much the next model thinks", () => {
  it("stays as it was where the model can", () => {
    expect(effortFor(offer("a", ["low", "high"]), "codex", "high")).toBe("high");
    expect(effortFor(offer("a", ["low"]), "codex", "high")).toBeNull();
  });

  it("is always said to Antigravity", () => {
    expect(effortFor(offer("a", ["low", "medium"]), "antigravity", null)).toBe("medium");
    expect(effortFor(offer("a", ["low"]), "antigravity", "high")).toBe("low");
    expect(effortFor(offer("a"), "antigravity", "high")).toBeNull();
  });

  it("has a name also for a level that the app does not know", () => {
    expect(effortLabel("high")).toBe("High");
    expect(effortLabel("xhigh")).toBe("Extra high");
    expect(effortLabel("persistent")).toBe("Persistent");
  });
});
