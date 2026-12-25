// Language state: the stored preference, the resolved language and everything that depends on it.
// One module-level store (no Provider) so plain functions, hooks and tests all read the same
// language, and a change reaches every subscribed component at once.
import { useSyncExternalStore } from 'react';

import type { MessageKey, ParamValue, Translate } from './format';
import { en } from './messages/en';
import { tr } from './messages/tr';
import {
  FALLBACK_LOCALE,
  LANGUAGE_PREFERENCES,
  LOCALES,
  type LanguagePreference,
  type Locale,
  type Message,
} from './types';

/** Local-only preference. Never sent anywhere. */
export const LANGUAGE_STORAGE_KEY = 'klauvie.language';

const CATALOGS: Record<Locale, Record<MessageKey, Message>> = { en, tr };

/** BCP 47 tag used for dates and numbers of each language. */
const FORMAT_TAG: Record<Locale, string> = { en: 'en-US', tr: 'tr-TR' };

export function isLocale(value: unknown): value is Locale {
  return typeof value === 'string' && (LOCALES as readonly string[]).includes(value);
}

export function isLanguagePreference(value: unknown): value is LanguagePreference {
  return typeof value === 'string' && (LANGUAGE_PREFERENCES as readonly string[]).includes(value);
}

/** The first supported language in the system's ordered list; English when none is supported. */
export function systemLocale(languages: readonly string[]): Locale {
  for (const tag of languages) {
    const primary = tag.toLowerCase().split('-')[0];
    if (isLocale(primary)) return primary;
  }
  return FALLBACK_LOCALE;
}

export function resolveLocale(
  preference: LanguagePreference,
  systemLanguages: readonly string[],
): Locale {
  return preference === 'system' ? systemLocale(systemLanguages) : preference;
}

const BYTES_PER_MEGABYTE = 1_000_000;

export interface I18n {
  readonly locale: Locale;
  readonly t: Translate;
  /** "14:16" / "2:16 PM" */
  clock: (at: number) => string;
  /** "10 Dec" / "Dec 10" */
  day: (at: number) => string;
  /** "10 December 2026" / "December 10, 2026": a group heading for an older day. */
  date: (at: number) => string;
  /** "10 Dec 2026 14:16" */
  dateTime: (at: number) => string;
  number: (value: number) => string;
  /** A fraction 0..1 as a percentage in the language's form (35 %, %35), whole by default. */
  percent: (fraction: number, digits?: 0 | 1) => string;
  /** A file size: "12.3 MB" / "12,3 MB" */
  size: (bytes: number) => string;
  lowercase: (text: string) => string;
}

function interpolate(
  template: string,
  params: Record<string, ParamValue>,
  formatNumber: (value: number) => string,
): string {
  return template.replace(/\{(\w+)\}/g, (placeholder, name: string) => {
    const value = params[name];
    if (value === undefined) return placeholder;
    return typeof value === 'number' ? formatNumber(value) : value;
  });
}

function createI18n(locale: Locale): I18n {
  const tag = FORMAT_TAG[locale];
  const numberFormat = new Intl.NumberFormat(tag);
  const plurals = new Intl.PluralRules(tag);
  const percentFormat = new Intl.NumberFormat(tag, { style: 'percent', maximumFractionDigits: 0 });
  const finePercentFormat = new Intl.NumberFormat(tag, {
    style: 'percent',
    maximumFractionDigits: 1,
  });
  const sizeFormat = new Intl.NumberFormat(tag, {
    style: 'unit',
    unit: 'megabyte',
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  });
  const clockFormat = new Intl.DateTimeFormat(tag, { hour: 'numeric', minute: '2-digit' });
  const dayFormat = new Intl.DateTimeFormat(tag, { day: 'numeric', month: 'short' });
  const dateFormat = new Intl.DateTimeFormat(tag, {
    day: 'numeric',
    month: 'long',
    year: 'numeric',
  });
  const dateTimeFormat = new Intl.DateTimeFormat(tag, {
    day: 'numeric',
    month: 'short',
    year: 'numeric',
    hour: 'numeric',
    minute: '2-digit',
  });
  const catalog = CATALOGS[locale];
  const formatNumber = (value: number) => numberFormat.format(value);

  const t = ((key: MessageKey, params: Record<string, ParamValue> = {}) => {
    const message = catalog[key];
    if (typeof message === 'string') return interpolate(message, params, formatNumber);
    const count = params.count;
    const form = typeof count === 'number' ? plurals.select(count) : 'other';
    const chosen = form === 'one' ? message.one : message.other;
    return interpolate(chosen, params, formatNumber);
  }) as Translate;

  return {
    locale,
    t,
    clock: (at) => clockFormat.format(at),
    day: (at) => dayFormat.format(at),
    date: (at) => dateFormat.format(at),
    dateTime: (at) => dateTimeFormat.format(at),
    number: formatNumber,
    percent: (fraction, digits = 0) =>
      (digits === 1 ? finePercentFormat : percentFormat).format(fraction),
    size: (bytes) => sizeFormat.format(bytes / BYTES_PER_MEGABYTE),
    lowercase: (text) => text.toLocaleLowerCase(tag),
  };
}

const instances = new Map<Locale, I18n>();
/** The translations of one language; instances are cached per language. */
export function i18nFor(locale: Locale): I18n {
  let instance = instances.get(locale);
  if (!instance) {
    instance = createI18n(locale);
    instances.set(locale, instance);
  }
  return instance;
}

// ---------------------------------------------------------------- store

function systemLanguages(): readonly string[] {
  if (typeof navigator === 'undefined') return [];
  const list = navigator.languages;
  return list && list.length > 0 ? list : [navigator.language];
}

function readStoredPreference(): LanguagePreference {
  try {
    const stored = window.localStorage.getItem(LANGUAGE_STORAGE_KEY);
    return isLanguagePreference(stored) ? stored : 'system';
  } catch {
    return 'system'; // Storage may be unavailable; the app still works for this run.
  }
}

function storePreference(preference: LanguagePreference): void {
  try {
    window.localStorage.setItem(LANGUAGE_STORAGE_KEY, preference);
  } catch {
    // Not persisted; the choice still applies until the app closes.
  }
}

let preference: LanguagePreference = 'system';
let current: I18n = i18nFor(FALLBACK_LOCALE);
const listeners = new Set<() => void>();

function apply(next: LanguagePreference): void {
  preference = next;
  current = i18nFor(resolveLocale(next, systemLanguages()));
  if (typeof document !== 'undefined') document.documentElement.lang = current.locale;
}

function notify(): void {
  for (const listener of listeners) listener();
}

/** Reads the stored preference again (also what runs once at start-up). */
export function loadLanguagePreference(): void {
  apply(readStoredPreference());
  notify();
}

/** Applies a language immediately, persists it and updates `<html lang>`. */
export function setLanguagePreference(next: LanguagePreference): void {
  storePreference(next);
  apply(next);
  notify();
}

export function getLanguagePreference(): LanguagePreference {
  return preference;
}

/** The current translations, for code that is not a component. Components use `useI18n`. */
export function getI18n(): I18n {
  return current;
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Current language; re-renders the component the moment the language changes. */
export function useI18n(): I18n {
  return useSyncExternalStore(subscribe, getI18n);
}

export function useLanguagePreference(): LanguagePreference {
  return useSyncExternalStore(subscribe, getLanguagePreference);
}

loadLanguagePreference();
if (typeof window !== 'undefined') {
  // In "system" mode the language follows the operating system while the app is open.
  window.addEventListener('languagechange', () => {
    if (preference === 'system') {
      apply('system');
      notify();
    }
  });
}
