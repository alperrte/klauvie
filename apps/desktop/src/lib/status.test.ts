import { Check, CheckCircle, CircleCheck } from 'lucide-react';
import { describe, expect, it } from 'vitest';

import { STATUS, statusLabel } from './status';

describe('status mapping', () => {
  it('never shows "ready for review" as success', () => {
    expect(STATUS.review.tone).toBe('review');
    expect([Check, CheckCircle, CircleCheck]).not.toContain(STATUS.review.icon);
  });

  it('never presents a status as working, live or done', () => {
    for (const spec of Object.values(STATUS)) {
      expect(spec.label).not.toMatch(/çalışıyor|canlı|bitti|tamamlandı|başarılı/i);
    }
  });

  it('adds the activity category to the activity label only', () => {
    expect(statusLabel('activity', 'Dosya düzenleme')).toBe('Son etkinlik: Dosya düzenleme');
    expect(statusLabel('activity')).toBe('Son etkinlik');
    expect(statusLabel('review', 'Dosya düzenleme')).toBe('İncelemeye hazır');
  });
});
