import { describe, expect, it } from 'vitest';

import { PAPER_TONES, deskTones, paperToneFor } from './paper';

describe('paperToneFor', () => {
  it('cycles peach → lavender → cream by arrival sequence', () => {
    expect([0, 1, 2, 3, 4, 5].map((n) => paperToneFor(n))).toEqual([
      'peach',
      'lavender',
      'cream',
      'peach',
      'lavender',
      'cream',
    ]);
  });

  it('depends only on the sequence, so removing another note never recolours a note', () => {
    const desk = [7, 8, 9].map((sequence) => ({ sequence, tone: paperToneFor(sequence) }));
    const afterRemoval = desk.filter((note) => note.sequence !== 8);
    expect(afterRemoval.map((note) => paperToneFor(note.sequence))).toEqual(
      afterRemoval.map((note) => note.tone),
    );
  });

  it('accepts 64-bit sequences as bigint or decimal string', () => {
    const max = 18446744073709551615n;
    expect(paperToneFor(max)).toBe(PAPER_TONES[Number(max % 3n)]);
    expect(paperToneFor('18446744073709551615')).toBe(paperToneFor(max));
  });

  it.each([-1, 1.5, Number.MAX_SAFE_INTEGER + 1, Number.NaN])('rejects number %s', (value) => {
    expect(() => paperToneFor(value)).toThrow(RangeError);
  });

  it.each(['', '-1', '1e3', ' 1', 'abc', '123456789012345678901'])('rejects string %j', (value) => {
    expect(() => paperToneFor(value)).toThrow(RangeError);
  });

  it('rejects a negative bigint', () => {
    expect(() => paperToneFor(-1n)).toThrow(RangeError);
  });
});

describe('deskTones', () => {
  it('gives up to three notes on the desk three different colours', () => {
    // Receipts 3 and 6 both prefer peach; the later one takes the next free tone.
    const tones = deskTones(['3', '6', '9']);
    expect(new Set(tones.values()).size).toBe(3);
    expect(tones.get('3')).toBe('peach');
    expect(tones.get('6')).toBe('lavender');
    expect(tones.get('9')).toBe('cream');
  });

  it('keeps each note on its own tone when nothing collides', () => {
    const tones = deskTones(['4', '2', '9']);
    expect([...tones.values()]).toEqual([paperToneFor('4'), paperToneFor('2'), paperToneFor('9')]);
  });

  it('is empty for an empty desk', () => {
    expect(deskTones([]).size).toBe(0);
  });
});
