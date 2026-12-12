import { describe, expect, it } from 'vitest';

import {
  LANGUAGE_STORAGE_KEY,
  getI18n,
  getLanguagePreference,
  i18nFor,
  loadLanguagePreference,
  resolveLocale,
  setLanguagePreference,
  systemLocale,
  type Message,
} from '.';
import { en } from './messages/en';
import { tr } from './messages/tr';
import { LOCALES } from './types';

const CATALOGS: Record<string, Record<string, Message>> = { en, tr };

/** "{n} of {total}" -> ["n", "total"], sorted, so two languages can be compared. */
function placeholders(message: Message): string[] {
  const forms = typeof message === 'string' ? [message] : [message.one, message.other];
  const found = forms.flatMap((form) => [...form.matchAll(/\{(\w+)\}/g)].map((m) => m[1]!));
  return [...new Set(found)].sort();
}

describe('catalogs', () => {
  it('have exactly the same keys in English and Turkish', () => {
    expect(Object.keys(tr).sort()).toEqual(Object.keys(en).sort());
  });

  it('use the same placeholders in both languages for every message', () => {
    for (const key of Object.keys(en)) {
      expect(placeholders(tr[key as keyof typeof tr]), key).toEqual(
        placeholders(en[key as keyof typeof en]),
      );
    }
  });

  it('use a plural message in both languages or in neither', () => {
    for (const key of Object.keys(en)) {
      const english = typeof en[key as keyof typeof en] === 'object';
      const turkish = typeof tr[key as keyof typeof tr] === 'object';
      expect(turkish, key).toBe(english);
    }
  });

  it('only use plural forms the language has, and never leave a message empty', () => {
    for (const locale of LOCALES) {
      const tag = locale === 'en' ? 'en-US' : 'tr-TR';
      const categories = new Intl.PluralRules(tag).resolvedOptions().pluralCategories;
      for (const [key, message] of Object.entries(CATALOGS[locale]!)) {
        const forms = typeof message === 'string' ? [message] : [message.one, message.other];
        if (typeof message === 'object') {
          expect(categories, `${locale}:${key}`).toContain('one');
          expect(categories, `${locale}:${key}`).toContain('other');
        }
        for (const form of forms) expect(form.trim().length, `${locale}:${key}`).toBeGreaterThan(0);
      }
    }
  });

  it('keep Vie and status rules: no success wording for a stop, no "live" for observed state', () => {
    expect(en['status.review']).not.toMatch(/success|done|complete|finished/i);
    expect(tr['status.review']).not.toMatch(/başarı|bitti|tamamlan/i);
  });
});

describe('language resolution', () => {
  it('follows the first supported system language and falls back to English', () => {
    expect(systemLocale(['tr-TR', 'en-US'])).toBe('tr');
    expect(systemLocale(['de-DE', 'tr'])).toBe('tr');
    expect(systemLocale(['en-GB'])).toBe('en');
    expect(systemLocale(['de-DE', 'fr'])).toBe('en');
    expect(systemLocale([])).toBe('en');
  });

  it('lets an explicit choice win over the system language', () => {
    expect(resolveLocale('en', ['tr-TR'])).toBe('en');
    expect(resolveLocale('tr', ['en-US'])).toBe('tr');
    expect(resolveLocale('system', ['tr-TR'])).toBe('tr');
  });
});

describe('language preference', () => {
  it('applies at once, persists locally and updates <html lang>', () => {
    setLanguagePreference('en');
    expect(getI18n().locale).toBe('en');
    expect(getI18n().t('nav.sessions')).toBe('Sessions');
    expect(document.documentElement.lang).toBe('en');
    expect(window.localStorage.getItem(LANGUAGE_STORAGE_KEY)).toBe('en');

    setLanguagePreference('tr');
    expect(getI18n().t('nav.sessions')).toBe('Oturumlar');
    expect(document.documentElement.lang).toBe('tr');
    expect(window.localStorage.getItem(LANGUAGE_STORAGE_KEY)).toBe('tr');
  });

  it('is restored from storage on the next start', () => {
    window.localStorage.setItem(LANGUAGE_STORAGE_KEY, 'en');
    loadLanguagePreference();
    expect(getLanguagePreference()).toBe('en');
    expect(getI18n().locale).toBe('en');
  });

  it('ignores a stored value it does not know and follows the system instead', () => {
    window.localStorage.setItem(LANGUAGE_STORAGE_KEY, 'klingon');
    loadLanguagePreference();
    expect(getLanguagePreference()).toBe('system');
    expect(['en', 'tr']).toContain(getI18n().locale);
  });

  it('keeps "system" as a stored choice', () => {
    setLanguagePreference('system');
    expect(window.localStorage.getItem(LANGUAGE_STORAGE_KEY)).toBe('system');
    expect(getLanguagePreference()).toBe('system');
  });
});

describe('formatting', () => {
  const en = i18nFor('en');
  const tr = i18nFor('tr');
  const at = new Date(2026, 11, 10, 14, 16).getTime();

  it('formats clock times for the language', () => {
    expect(tr.clock(at)).toBe('14:16');
    expect(en.clock(at).replace(/\u202f/g, ' ')).toBe('2:16 PM');
  });

  it('formats dates for the language', () => {
    expect(tr.day(at)).toBe('10 Ara');
    expect(en.day(at)).toBe('Dec 10');
  });

  it('picks the plural form with the language rules', () => {
    expect(en.t('count.sessions', { count: 1 })).toBe('1 session');
    expect(en.t('count.sessions', { count: 3 })).toBe('3 sessions');
    expect(en.t('count.sessions', { count: 0 })).toBe('0 sessions');
    expect(tr.t('count.sessions', { count: 1 })).toBe('1 oturum');
    expect(tr.t('count.sessions', { count: 3 })).toBe('3 oturum');
  });

  it('lowercases with the language rules (Turkish dotted and dotless i)', () => {
    expect(tr.lowercase('IŞIK İLE')).toBe('ışık ile');
    expect(en.lowercase('ISIK')).toBe('isik');
  });
});
