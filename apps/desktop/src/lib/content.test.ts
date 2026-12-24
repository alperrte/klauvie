import { describe, expect, it } from 'vitest';

import { i18nFor } from '../i18n';
import {
  MINUTE,
  NOW,
  notification,
  permission,
  question,
  questions,
  session,
} from '../test/factories';
import {
  contentLead,
  contentPreview,
  contentTense,
  contentText,
  moreQuestions,
  operationLabel,
} from './content';
import { noteStatusText } from './sessions';

const tr = i18nFor('tr');
const en = i18nFor('en');

describe('contentPreview', () => {
  it('falls back to the generic texts without content', () => {
    expect(contentPreview(en, null)).toBeUndefined();
    expect(moreQuestions(en, null)).toBeUndefined();
  });

  it('previews the first question as received, never translated', () => {
    const content = questions([question({ text: 'Hangi depo?' }), question({ text: 'Second?' })]);
    expect(contentPreview(en, content)).toBe('Hangi depo?');
    expect(contentPreview(tr, content)).toBe('Hangi depo?');
    expect(moreQuestions(en, content)).toBe('+1 more question');
    expect(moreQuestions(tr, content)).toBe('+1 soru daha');
    expect(moreQuestions(en, questions())).toBeUndefined();
  });

  it('summarises a permission by tool and what it acts on', () => {
    expect(contentPreview(en, permission())).toBe('Bash · cargo');
    expect(
      contentPreview(
        en,
        permission({ tool: 'Edit', operation: 'fileEdit', program: null, target: 'main.rs' }),
      ),
    ).toBe('Edit · main.rs');
    const bare = permission({ tool: 'Glob', operation: 'search', program: null, detail: null });
    expect(contentPreview(en, bare)).toBe('Glob · Search files');
    expect(contentPreview(tr, bare)).toBe('Glob · Dosyalarda arama');
  });

  it('labels every operation in both languages', () => {
    for (const operation of ['command', 'fileEdit', 'fileRead', 'search', 'other'] as const) {
      expect(operationLabel(en, operation)).not.toMatch(/content\./);
      expect(operationLabel(tr, operation)).not.toMatch(/content\./);
    }
  });
});

describe('contentText', () => {
  it('writes every question with its options, as received', () => {
    const content = questions([
      question({
        header: 'Storage',
        text: 'Which one?',
        options: [
          { label: 'SQLite', description: 'One local file' },
          { label: 'Memory', description: null },
        ],
      }),
      question({ header: null, text: 'Second?', options: [] }),
    ]);
    const text = 'Storage\nWhich one?\n- SQLite: One local file\n- Memory\n\nSecond?';
    expect(contentText(en, content)).toBe(text);
    expect(contentText(tr, content)).toBe(text);
  });

  it('writes only the permission fields that are known', () => {
    const content = permission({ program: null, target: 'a.rs', detail: null });
    expect(contentText(en, content)).toBe('Tool: Bash\nAction: Run a command\nFile: a.rs');
    expect(contentText(tr, content)).toBe('Araç: Bash\nİşlem: Komut çalıştırma\nDosya: a.rs');
  });
});

describe('contentTense', () => {
  const asked = notification({ kind: { kind: 'needsAttention', attention: 'question' } });
  const waitingSession = session({ state: { kind: 'needsAttention', attention: 'question' } });

  it('speaks of a current wait only while the verified session still waits', () => {
    expect(contentTense(asked, waitingSession)).toBe('waiting');
  });

  it('uses the past tense once the wait is over, dismissed or unknown', () => {
    expect(contentTense(asked, session({ state: { kind: 'readyToReview' } }))).toBe('past');
    expect(contentTense({ ...asked, dismissedAt: NOW - MINUTE }, waitingSession)).toBe('past');
    expect(contentTense(asked, undefined)).toBe('past');
  });

  it('marks a session from the previous run as last known', () => {
    expect(contentTense(asked, { ...waitingSession, freshness: 'lastKnown' })).toBe('lastKnown');
  });

  it('writes the heading for each tense and count', () => {
    const two = questions([question(), question()]);
    expect(contentLead(en, questions(), 'waiting')).toBe('Question waiting for your answer');
    expect(contentLead(en, two, 'past')).toBe('2 questions it asked');
    expect(contentLead(tr, two, 'lastKnown')).toBe('Yeniden başlatmadan önce sorulan 2 soru');
    expect(contentLead(tr, permission(), 'waiting')).toBe('Beklediği izin');
    expect(contentLead(en, permission(), 'past')).toBe('Permission it asked for');
  });
});

describe('noteStatusText', () => {
  it('keeps the status label while the session is verified in this run', () => {
    expect(noteStatusText(tr, 'question', session())).toBe('Yanıtını bekliyor');
  });

  it('speaks in the past tense for a session from the previous run', () => {
    const stale = session({ freshness: 'lastKnown' });
    expect(noteStatusText(en, 'question', stale)).toBe(
      'Before the restart: was waiting for your answer',
    );
    expect(noteStatusText(tr, 'permission', stale)).toBe(
      'Yeniden başlatmadan önce: izin bekliyordu',
    );
  });
});
