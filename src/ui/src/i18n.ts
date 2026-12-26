import i18n, { type BackendModule, type ResourceLanguage } from "i18next";
import { initReactI18next } from "react-i18next";
import en from "./locales/en";

/** The texts of every language but English, which is always there: it stands
 *  in for a text another language doesn't have. */
const LOADERS = {
  es: () => import("./locales/es"),
  "pt-BR": () => import("./locales/pt-BR"),
  ja: () => import("./locales/ja"),
  "zh-CN": () => import("./locales/zh-CN"),
  de: () => import("./locales/de"),
  fr: () => import("./locales/fr"),
};

export const SUPPORTED_LANGUAGES = ["en", "es", "pt-BR", "ja", "zh-CN", "de", "fr"] as const;
export type SupportedLanguage = (typeof SUPPORTED_LANGUAGES)[number];

export function isSupportedLanguage(lang: string): lang is SupportedLanguage {
  return (SUPPORTED_LANGUAGES as readonly string[]).includes(lang);
}

/** `./common.json` → `common` */
function byNamespace(files: Record<string, unknown>): ResourceLanguage {
  return Object.fromEntries(
    Object.entries(files).map(([path, texts]) => [path.slice(2, -".json".length), texts]),
  ) as ResourceLanguage;
}

/** `changeLanguage` waits for this, so no text shows before it is there. */
const languageFiles: BackendModule = {
  type: "backend",
  init: () => {},
  read: (language, namespace, done) => {
    if (!(language in LOADERS)) {
      done(null, {});
      return;
    }
    LOADERS[language as keyof typeof LOADERS]().then(
      // A language without the namespace shows the English texts.
      (files) => done(null, byNamespace(files.default)[namespace] ?? {}),
      (error: Error) => done(error, null),
    );
  },
};

const english = byNamespace(en);

void i18n
  .use(languageFiles)
  .use(initReactI18next)
  .init({
    lng: "en",
    fallbackLng: "en",
    load: "currentOnly",
    initAsync: false,
    ns: Object.keys(english),
    defaultNS: "common",
    resources: { en: english },
    partialBundledLanguages: true,
    interpolation: {
      escapeValue: false,
      // Who holds a session, where nobody says that it is another one.
      defaultVariables: { agent: "Claude" },
    },
  });

/** `{{agent, of}}` where a language changes the name itself: "Claudes Frage",
 *  "la question d’Antigravity". */
i18n.services.formatter?.add("of", (name: string, language) => {
  if (language === "de") return /[sxzß]$/i.test(name) ? `${name}’` : `${name}s`;
  if (language === "fr") return /^[aeiouyh]/i.test(name) ? `d’${name}` : `de ${name}`;
  return name;
});

export default i18n;
