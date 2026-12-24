// The voice manifest is the contract between the recordings (never in the repository) and the app.
import { describe, expect, it } from 'vitest';

import manifest from '../../../../assets/vie/audio/voice_lines.json';
import checkDist from '../../scripts/check-dist.mjs?raw';

const PROVIDER_EVENTS = [
  'question',
  'review',
  'limit_75',
  'limit_90',
  'limit_reached',
  'limit_renewed',
];
const EVENTS = [
  ...PROVIDER_EVENTS.flatMap((event) => [`claude_${event}`, `codex_${event}`]),
  // Codex permission requests are not supported today, so there is no such line.
  'claude_permission',
  'setup_welcome',
  'setup_verified',
  'setup_ready',
];

const lines = Object.entries(manifest.lines).flatMap(([event, line]) =>
  (['tr', 'en'] as const).map((language) => ({ event, language, text: line[language].text })),
);

describe('voice manifest', () => {
  it('has exactly the 16 events, each in both languages', () => {
    expect(Object.keys(manifest.lines).sort()).toEqual([...EVENTS].sort());
    expect(lines).toHaveLength(32);
    expect(new Set(lines.map((line) => line.language + line.text)).size).toBe(32);
  });

  it.each(lines)('$event ($language) names its own provider only', ({ event, text }) => {
    expect(/\bClaude\b/.test(text)).toBe(event.startsWith('claude_'));
    expect(/\bCodex\b/.test(text)).toBe(event.startsWith('codex_'));
  });

  it('is fully covered by the distribution check', () => {
    const source = /const VOICE = \/(.+)\/;/.exec(checkDist)?.[1];
    const guard = new RegExp(source ?? '(?!)');
    for (const { event, language } of lines) expect(`vie_${language}_${event}`).toMatch(guard);
  });
});
