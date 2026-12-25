/**
 * Paper (post-it) tones (UI_DESIGN §2.4). The colour carries no meaning: status is told by icon
 * and text, the provider by its mark and name.
 */
export const PAPER_TONES = ['peach', 'lavender', 'cream'] as const;
export type PaperTone = (typeof PAPER_TONES)[number];

/**
 * Returns the tone for a note from its stable arrival sequence (round robin: peach → lavender →
 * cream). It depends on nothing else, so filtering, sorting or another note leaving the desk
 * never recolours a note.
 *
 * The sequence may be a 64-bit backend value carried as a decimal string, so it is handled as a
 * BigInt. Invalid input throws instead of silently picking a colour.
 */
export function paperToneFor(sequence: bigint | number | string): PaperTone {
  const value = toSequence(sequence);
  const index = Number(value % 3n);
  return PAPER_TONES[index] as PaperTone;
}

function toSequence(sequence: bigint | number | string): bigint {
  if (typeof sequence === 'bigint') {
    if (sequence < 0n) throw new RangeError('paper sequence must not be negative');
    return sequence;
  }
  if (typeof sequence === 'number') {
    if (!Number.isSafeInteger(sequence) || sequence < 0) {
      throw new RangeError('paper sequence must be a non-negative safe integer');
    }
    return BigInt(sequence);
  }
  if (!/^\d{1,20}$/.test(sequence)) {
    throw new RangeError('paper sequence must be a decimal string');
  }
  return BigInt(sequence);
}

/**
 * Tones for the notes shown together on the desk (KL-014G.1 §6), in desk order. Each note keeps
 * its own tone (paperToneFor) unless an earlier note on the desk already has it; then it takes the
 * next free tone, so up to three notes never share a colour. A note may change tone only when a
 * note it collided with leaves the desk. The colour still carries no meaning.
 */
export function deskTones(receipts: readonly string[]): Map<string, PaperTone> {
  const tones = new Map<string, PaperTone>();
  const used = new Set<PaperTone>();
  for (const receipt of receipts) {
    const own = PAPER_TONES.indexOf(paperToneFor(receipt));
    let tone = PAPER_TONES[own] as PaperTone;
    for (let step = 0; step < PAPER_TONES.length; step += 1) {
      const candidate = PAPER_TONES[(own + step) % PAPER_TONES.length] as PaperTone;
      if (!used.has(candidate)) {
        tone = candidate;
        break;
      }
    }
    used.add(tone);
    tones.set(receipt, tone);
  }
  return tones;
}
