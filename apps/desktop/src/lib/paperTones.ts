import { createContext, useCallback, useContext } from 'react';

import { paperToneFor, type PaperTone } from './paper';

/**
 * The desk's tones (deskTones), shared so a note has the same colour on the desk, on its session
 * card and on its slip in the detail panel. Notes not on the desk use paperToneFor.
 */
export const PaperTonesContext = createContext<ReadonlyMap<string, PaperTone>>(new Map());

export function usePaperTone(): (receipt: string) => PaperTone {
  const tones = useContext(PaperTonesContext);
  return useCallback((receipt: string) => tones.get(receipt) ?? paperToneFor(receipt), [tones]);
}
