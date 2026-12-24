import { useEffect, useState } from 'react';

const COPIED_MS = 2500;

export type CopyState = 'idle' | 'copied' | 'failed';

/**
 * Copies text to the clipboard on the user's click. "Copied" clears itself; a failure stays until
 * the next try, because the user then has to select the text themselves.
 */
export function useCopy(): { state: CopyState; copy: (text: string) => Promise<void> } {
  const [state, setState] = useState<CopyState>('idle');

  useEffect(() => {
    if (state !== 'copied') return;
    const timer = setTimeout(() => setState('idle'), COPIED_MS);
    return () => clearTimeout(timer);
  }, [state]);

  const copy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setState('copied');
    } catch {
      setState('failed');
    }
  };

  return { state, copy };
}
