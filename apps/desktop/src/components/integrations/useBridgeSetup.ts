import { useEffect, useState } from 'react';

import { api, toAppError } from '../../api/client';
import type { AppError, BridgePresence, BridgeTargetView, EnvironmentView } from '../../api/types';

export interface BridgeSetup {
  /** The VS Codes that miss the current extension and can get it from here. */
  targets: readonly BridgeTargetView[];
  /** The targets on screen in the dialog; null while nothing is asked. */
  asked: readonly BridgeTargetView[] | null;
  busy: boolean;
  error: AppError | null;
  /** Whether an open VS Code window answers; null while that is not known. */
  connected: boolean | null;
  /** An older version was replaced here, and open windows still run it. */
  updated: boolean;
  ask: () => void;
  cancel: () => void;
  confirm: () => void;
}

export const isOutdated = ({ state }: BridgeTargetView) => state === 'outdated';

const wantsBridge = (target: BridgeTargetView) => target.state === 'missing' || isOutdated(target);

/** What is known about the extension beyond being installed: only an answer counts as connected. */
export function bridgeState(state: BridgePresence, { targets, connected, updated }: BridgeSetup) {
  if (state === 'missing' && targets.length === 0) return 'noEditor';
  if (state !== 'current') return state;
  if (updated) return 'updated';
  if (connected === null) return state;
  return connected ? 'connected' : 'waiting';
}

/**
 * Adding Klauvie Bridge to VS Code, only after a dialog. `onDone` looks at the computer again: it
 * also runs after a failure, since one VS Code may have the extension and the other one not.
 */
export function useBridgeSetup(
  environment: EnvironmentView | null,
  onDone: () => void,
): BridgeSetup {
  const [asked, setAsked] = useState<BridgeSetup['asked']>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [connected, setConnected] = useState<boolean | null>(null);
  const [updated, setUpdated] = useState(false);
  const targets = environment?.bridgeTargets.filter(wantsBridge) ?? [];

  // Asked anew after every look at the computer, and when the user comes back from VS Code.
  useEffect(() => {
    if (environment?.bridge !== 'current') return;
    let current = true;
    const check = () => {
      api.bridgeConnected().then(
        (answer) => current && setConnected(answer),
        () => current && setConnected(null),
      );
    };
    check();
    window.addEventListener('focus', check);
    return () => {
      current = false;
      window.removeEventListener('focus', check);
    };
  }, [environment]);

  const confirm = async () => {
    if (!asked) return;
    setBusy(true);
    setError(null);
    try {
      await api.installBridge(asked.map(({ editor }) => editor));
      setUpdated(asked.some(isOutdated));
    } catch (thrown) {
      setError(toAppError(thrown));
    }
    setBusy(false);
    setAsked(null);
    onDone();
  };

  return {
    targets,
    asked,
    busy,
    error,
    connected,
    updated,
    ask: () => {
      setError(null);
      setAsked(targets);
    },
    cancel: () => setAsked(null),
    confirm: () => void confirm(),
  };
}
