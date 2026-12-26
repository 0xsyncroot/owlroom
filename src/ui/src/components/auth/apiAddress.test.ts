import { describe, expect, it } from "vitest";
import { isOtherAddress, isUnencrypted, startsLikeWeb } from "./apiAddress";

describe("isOtherAddress", () => {
  it("knows an address however it is written", () => {
    const saved = "https://gw.example.com";
    for (const typed of [saved, "https://gw.example.com/", " https://GW.example.com/v1 ", "https://gw.example.com/v1/messages"]) {
      expect(isOtherAddress(typed, saved), typed).toBe(false);
    }
    for (const typed of ["", "https://gw.example.org", "http://gw.example.com", "https://gw.example.com/team"]) {
      expect(isOtherAddress(typed, saved), typed).toBe(true);
    }
  });

  it("takes an empty one for Anthropic", () => {
    expect(isOtherAddress("", null)).toBe(false);
    expect(isOtherAddress("https://api.anthropic.com", null)).toBe(false);
    expect(isOtherAddress("https://gw.example.com", null)).toBe(true);
  });
});

describe("isUnencrypted", () => {
  it("warns about http on another machine only", () => {
    for (const typed of ["http://gw.example.com", "HTTP://10.0.0.1:4000"]) {
      expect(isUnencrypted(typed), typed).toBe(true);
    }
    for (const typed of ["", "https://gw.example.com", "http://localhost:4000", "http://127.0.0.1", "http://[::1]:4000", "http:"]) {
      expect(isUnencrypted(typed), typed).toBe(false);
    }
  });
});

describe("startsLikeWeb", () => {
  it("tells a missing start from another mistake", () => {
    for (const typed of ["http://gw example.com", " HTTPS://"]) expect(startsLikeWeb(typed), typed).toBe(true);
    for (const typed of ["", "gw.example.com", "ftp://gw.example.com", "http:/gw"]) {
      expect(startsLikeWeb(typed), typed).toBe(false);
    }
  });
});
