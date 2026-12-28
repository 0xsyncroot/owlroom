import { beforeAll, describe, expect, it } from "vitest";
import i18n from "../../../i18n";
import en from "../../../locales/en/documents.json";
import fr from "../../../locales/fr/documents.json";

describe("document card strings", () => {
  // As the app does before it shows a language: see `languageFiles`.
  beforeAll(() => i18n.loadLanguages(["fr", "de"]));

  it("has every chat.* key in English and French", () => {
    // French adds `_many` plural forms; every other key matches.
    const frKeys = Object.keys(fr.chat).filter((k) => !k.endsWith("_many"));
    expect(frKeys.sort()).toEqual(Object.keys(en.chat).sort());
  });

  it("translates and falls back", () => {
    expect(i18n.t("documents:chat.writing", { lng: "fr" })).toBe("Rédaction d'un artefact");
    expect(i18n.t("documents:chat.writing", { lng: "de" })).toBe("Writing an artifact");
    expect(i18n.t("documents:chat.row_search_hits", { lng: "en", count: 1 })).toBe("1 hit");
    expect(i18n.t("documents:chat.row_search_hits", { lng: "fr", count: 3 })).toBe("3 résultats");
  });
});
