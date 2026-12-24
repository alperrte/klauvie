import { beforeEach, describe, expect, it } from 'vitest';

import { readLastCheck, storeLastCheck } from './lastCheck';

const KEY = 'klauvie.update.checkedAt';

describe('the time of the last check', () => {
  beforeEach(() => window.localStorage.clear());

  it('is unknown before the first check and kept afterwards', () => {
    expect(readLastCheck()).toBeNull();
    storeLastCheck(1_000);
    expect(readLastCheck()).toBe(1_000);
  });

  it.each(['', 'yesterday', '-5', '1.5', '99999999999999999999'])('ignores %j', (stored) => {
    window.localStorage.setItem(KEY, stored);
    expect(readLastCheck()).toBeNull();
  });

  it('ignores a time that has not come yet', () => {
    storeLastCheck(2_000);
    expect(readLastCheck(1_999)).toBeNull();
  });
});
