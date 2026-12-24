// When Klauvie last got an answer about published versions. Only the time is kept, in this
// window's localStorage; the answer itself is never stored, because it goes out of date.

const LAST_CHECK_KEY = 'klauvie.update.checkedAt';

/** `null` when no check has succeeded yet, or the stored time cannot be true. */
export function readLastCheck(now = Date.now()): number | null {
  let raw: string | null;
  try {
    raw = window.localStorage.getItem(LAST_CHECK_KEY);
  } catch {
    return null; // Storage may be unavailable; the time is only informative.
  }
  if (raw === null || !/^\d{1,16}$/.test(raw)) return null;
  const at = Number(raw);
  return at <= now ? at : null;
}

export function storeLastCheck(at: number): void {
  try {
    window.localStorage.setItem(LAST_CHECK_KEY, String(at));
  } catch {
    // Not persisted; the time is still shown until the section closes.
  }
}
