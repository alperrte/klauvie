// Language types shared by the catalogs and the runtime. Adding a language means: add it to
// LOCALES, add a catalog typed as `Catalog` (the compiler lists every missing key) and a
// formatting tag in runtime.ts.

/** Languages the interface is translated into. English is the source of truth and the fallback. */
export const LOCALES = ['en', 'tr'] as const;
export type Locale = (typeof LOCALES)[number];

export const FALLBACK_LOCALE: Locale = 'en';

/** What the user picks: a language, or "follow the system". */
export const LANGUAGE_PREFERENCES = ['system', ...LOCALES] as const;
export type LanguagePreference = (typeof LANGUAGE_PREFERENCES)[number];

/** Plural forms of one message. `Intl.PluralRules` picks the form; `other` is always required. */
export interface PluralMessage {
  readonly one: string;
  readonly other: string;
}

export type Message = string | PluralMessage;
