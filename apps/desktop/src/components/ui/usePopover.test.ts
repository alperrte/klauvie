import { describe, expect, it } from 'vitest';

import { computePlacement } from './usePopover';

const base = { boundaryTop: 0, boundaryBottom: 800, gap: 6, margin: 8 };

describe('computePlacement', () => {
  it('opens below when it fits', () => {
    expect(
      computePlacement({ ...base, triggerTop: 20, triggerBottom: 60, popoverHeight: 140 }),
    ).toEqual({ side: 'down' });
  });

  it('opens above when below is too small and above fits', () => {
    expect(
      computePlacement({ ...base, triggerTop: 700, triggerBottom: 740, popoverHeight: 140 }),
    ).toEqual({ side: 'up' });
  });

  it('stays below with a capped height when below has more room', () => {
    expect(
      computePlacement({
        ...base,
        boundaryBottom: 300,
        triggerTop: 100,
        triggerBottom: 140,
        popoverHeight: 400,
      }),
    ).toEqual({ side: 'down', maxHeight: 146 });
  });

  it('caps the larger side when neither fits', () => {
    expect(
      computePlacement({
        ...base,
        boundaryBottom: 400,
        triggerTop: 250,
        triggerBottom: 290,
        popoverHeight: 500,
      }),
    ).toEqual({ side: 'up', maxHeight: 236 });
  });

  it('respects a scroll container boundary', () => {
    expect(
      computePlacement({
        ...base,
        boundaryTop: 200,
        boundaryBottom: 500,
        triggerTop: 400,
        triggerBottom: 440,
        popoverHeight: 120,
      }),
    ).toEqual({ side: 'up' });
  });
});
