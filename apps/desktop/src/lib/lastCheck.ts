// When Klauvie asked about published versions, and whether it may ask on its own. Kept in this
// window's localStorage; the answer itself is never stored, because it goes out of date.

const LAST_CHECK_KEY = 'klauvie.update.checkedAt';
const LAST_ATTEMPT_KEY = 'klauvie.update.askedAt';
const AUTOMATIC_KEY = 'klauvie.update.automatic';
const OFF = 'off';

function read(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null; // Storage may be unavailable; every value here has a default.
  }
}

function store(key: string, value: string): void {
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // Not persisted; it still counts until the window closes.
  }
}

/** A time that is missing, not a time or still to come is `null`. */
function readTime(key: string, now: number): number | null {
  const raw = read(key);
  if (raw === null || !/^\d{1,16}$/.test(raw)) return null;
  const at = Number(raw);
  return at <= now ? at : null;
}

/** The last check that got an answer. */
export const readLastCheck = (now = Date.now()) => readTime(LAST_CHECK_KEY, now);
export const storeLastCheck = (at: number) => store(LAST_CHECK_KEY, String(at));

/** The last check of any kind, answered or not: a failing one must not be repeated all day. */
export const readLastAttempt = (now = Date.now()) => readTime(LAST_ATTEMPT_KEY, now);
export const storeLastAttempt = (at: number) => store(LAST_ATTEMPT_KEY, String(at));

/** On unless the user turned it off. */
export const readAutomatic = () => read(AUTOMATIC_KEY) !== OFF;
export const storeAutomatic = (on: boolean) => store(AUTOMATIC_KEY, on ? 'on' : OFF);
