import {
  createContext,
  useContext,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { en } from "./locales/en";
import { zhHant } from "./locales/zh-Hant";
import type { Locale, MessageKey, Messages } from "./types";

const STORAGE_KEY = "mc-server-manager.locale";

const catalogs: Record<Locale, Messages> = {
  "zh-Hant": zhHant,
  en,
};

function detectLocale(): Locale {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved === "zh-Hant" || saved === "en") return saved;
  } catch {
    // ignore
  }
  const lang = navigator.language.toLowerCase();
  if (lang.startsWith("zh")) return "zh-Hant";
  return "en";
}

type Vars = Record<string, string | number>;

interface I18nValue {
  locale: Locale;
  setLocale: (locale: Locale) => void;
  t: (key: MessageKey, vars?: Vars) => string;
}

const I18nContext = createContext<I18nValue | null>(null);

function format(template: string, vars?: Vars): string {
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (_, name: string) =>
    vars[name] != null ? String(vars[name]) : `{${name}}`,
  );
}

export function I18nProvider({ children }: { children: ReactNode }) {
  const [locale, setLocaleState] = useState<Locale>(detectLocale);

  function setLocale(next: Locale) {
    setLocaleState(next);
    try {
      localStorage.setItem(STORAGE_KEY, next);
    } catch {
      // ignore
    }
    document.documentElement.lang = next === "zh-Hant" ? "zh-Hant" : "en";
  }

  const value = useMemo<I18nValue>(() => {
    const messages = catalogs[locale];
    return {
      locale,
      setLocale,
      t: (key, vars) => format(messages[key] ?? en[key] ?? key, vars),
    };
  }, [locale]);

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nValue {
  const ctx = useContext(I18nContext);
  if (!ctx) throw new Error("useI18n must be used within I18nProvider");
  return ctx;
}
