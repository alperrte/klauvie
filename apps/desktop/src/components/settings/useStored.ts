import { useCallback, useEffect, useState } from 'react';

export interface Stored<T> {
  /** `null` until it was read. */
  value: T | null;
  setValue: (value: T) => void;
  failed: boolean;
  retry: () => void;
}

/** A setting kept by the backend: read when the field appears, and again on `retry`. */
export function useStored<T>(read: () => Promise<T>): Stored<T> {
  const [value, setValue] = useState<T | null>(null);
  const [failed, setFailed] = useState(false);
  // Grows on every retry; the effect reads again each time.
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let active = true;
    read().then(
      (stored) => {
        if (!active) return;
        setValue(stored);
        setFailed(false);
      },
      () => {
        if (active) setFailed(true);
      },
    );
    return () => {
      active = false;
    };
  }, [read, attempt]);
  const retry = useCallback(() => setAttempt((n) => n + 1), []);
  return { value, setValue, failed, retry };
}
