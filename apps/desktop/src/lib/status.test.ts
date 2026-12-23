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
    // "Subagents running" is the one exception: it rests on the provider's own report of tasks
    // still in flight (Claude Stop `background_tasks`), never on observed activity alone.
    const kinds = (Object.keys(STATUS) as StatusKind[]).filter((kind) => kind !== 'agents');
    for (const kind of kinds) {
      expect(statusLabel(tr, kind)).not.toMatch(/çalışıyor|canlı|bitti|tamamlandı|başarılı/i);
      expect(statusLabel(en, kind)).not.toMatch(/working|live|done|complete|success/i);
    }
    expect(statusLabel(tr, 'agents')).not.toMatch(/canlı|bitti|tamamlandı|başarılı/i);
    expect(statusLabel(en, 'agents')).not.toMatch(/live|done|complete|success/i);
  });

  it('never shows running subagents as ready to review', () => {
    expect(STATUS.agents.tone).toBe('active');
    expect(STATUS.agents.icon).not.toBe(STATUS.review.icon);
  });

  it('adds the activity category to the activity label only', () => {
    expect(statusLabel(tr, 'activity', 'Dosya düzenleme')).toBe('Son etkinlik: Dosya düzenleme');
    expect(statusLabel(tr, 'activity')).toBe('Son etkinlik');
    expect(statusLabel(tr, 'review', 'Dosya düzenleme')).toBe('İncelemeye hazır');
  });
});
