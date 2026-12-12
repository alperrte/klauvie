import { Check, CheckCircle, CircleCheck } from 'lucide-react';
import { describe, expect, it } from 'vitest';

import { i18nFor } from '../i18n';
import { STATUS, statusLabel, type StatusKind } from './status';

const tr = i18nFor('tr');
const en = i18nFor('en');

describe('status mapping', () => {
  it('never shows "ready for review" as success', () => {
    expect(STATUS.review.tone).toBe('review');
    expect([Check, CheckCircle, CircleCheck]).not.toContain(STATUS.review.icon);
  });

  it('never presents a status as working, live or done', () => {
    for (const kind of Object.keys(STATUS) as StatusKind[]) {
      expect(statusLabel(tr, kind)).not.toMatch(/çalışıyor|canlı|bitti|tamamlandı|başarılı/i);
      expect(statusLabel(en, kind)).not.toMatch(/working|live|done|complete|success/i);
    }
  });

  it('adds the activity category to the activity label only', () => {
    expect(statusLabel(tr, 'activity', 'Dosya düzenleme')).toBe('Son etkinlik: Dosya düzenleme');
    expect(statusLabel(tr, 'activity')).toBe('Son etkinlik');
    expect(statusLabel(tr, 'review', 'Dosya düzenleme')).toBe('İncelemeye hazır');
  });
});
