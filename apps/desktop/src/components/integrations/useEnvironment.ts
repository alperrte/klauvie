import { useCallback, useEffect, useRef, useState } from 'react';

import { api, toAppError } from '../../api/client';
import type { AppError, EnvironmentView } from '../../api/types';

export interface EnvironmentScan {
  /** The last answer; kept while a new scan runs and when it fails. */
  environment: EnvironmentView | null;
  /** Why the last scan gave no answer. */
  error: AppError | null;
  scanning: boolean;
  /** The user looked again and found exactly what was there before. */
  unchanged: boolean;
  scan: () => void;
}

/** What is installed on this computer. Asked once when a step opens, then only by the user. */
export function useEnvironment(): EnvironmentScan {
  const [state, setState] = useState<Omit<EnvironmentScan, 'scan'>>({
    environment: null,
    error: null,
    scanning: true,
    unchanged: false,
  });
  const pending = useRef(false);

  const read = useCallback(() => {
    if (pending.current) return;
    pending.current = true;
    api
      .environment()
      .then(
        (environment) =>
          setState((last) => ({
            environment,
            error: null,
            scanning: false,
            unchanged: JSON.stringify(last.environment) === JSON.stringify(environment),
          })),
        (thrown: unknown) => {
          const error = toAppError(thrown);
          // The kind only: no path, no payload.
          console.error(`Klauvie could not look at the environment: ${error.kind}`);
          setState((last) => ({ ...last, error, scanning: false, unchanged: false }));
        },
      )
      .finally(() => {
        pending.current = false;
      });
  }, []);

  useEffect(read, [read]);

  const scan = useCallback(() => {
    setState((last) => ({ ...last, scanning: true }));
    read();
  }, [read]);

  return { ...state, scan };
}
