import { useCallback, useEffect, useRef, useState } from 'react';

import {
  readAutomatic,
  readLastAttempt,
  readLastCheck,
  storeAutomatic,
  storeLastAttempt,
  storeLastCheck,
} from '../lib/lastCheck';
import { api, onInstallChanged, toAppError } from './client';
import type { AppError, InstallView, UpdateView } from './types';

/** An automatic check waits this long after the start, so it never slows the start down. */
const FIRST_CHECK_DELAY = 10_000;
const AUTOMATIC_INTERVAL = 24 * 3_600_000;

export type UpdateAnswer = { view: UpdateView } | { error: AppError; offline: boolean };
type NewerVersion = Extract<UpdateView, { kind: 'newer' }>;

export interface UpdatesState {
  checking: boolean;
  /** What the last check found; an automatic check that failed leaves nothing here. */
  answer: UpdateAnswer | null;
  checkedAt: number | null;
  check: () => Promise<void>;
  automatic: boolean;
  setAutomatic: (on: boolean) => void;
  install: InstallView;
  /** The version to tell the user about outside Settings, until they have seen or put it off. */
  announced: string | null;
  acknowledge: () => void;
  /** Not now: the found version is put away and a finished download is thrown away. */
  later: () => Promise<void>;
}

/** The installation as the backend reports it: read once, then followed by its events. */
function useInstall(): InstallView {
  const [install, setInstall] = useState<InstallView>({ kind: 'idle' });
  useEffect(() => {
    let active = true;
    let told = false;
    let unlisten: (() => void) | undefined;
    onInstallChanged((view) => {
      told = true;
      setInstall(view);
    })
      .then((stop) => {
        if (!active) {
          stop();
          return undefined;
        }
        unlisten = stop;
        return api.updateInstall();
      })
      .then(
        (view) => {
          // An event that came meanwhile is newer than this answer.
          if (view && active && !told) setInstall(view);
        },
        () => undefined,
      );
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);
  return install;
}

const newerVersion = (answer: UpdateAnswer | null): NewerVersion | null =>
  answer && 'view' in answer && answer.view.kind === 'newer' ? answer.view : null;

/**
 * Newer versions of Klauvie: asked for by the user, or by itself at most once a day. Downloading
 * and installing are always the user's own steps.
 */
export function useUpdates(): UpdatesState {
  const install = useInstall();
  const [checking, setChecking] = useState(false);
  const [answer, setAnswer] = useState<UpdateAnswer | null>(null);
  const [checkedAt, setCheckedAt] = useState(() => readLastCheck());
  const [automatic, setAutomaticState] = useState(readAutomatic);
  const [acknowledged, setAcknowledged] = useState<string | null>(null);
  const lastAttempt = useRef(readLastAttempt());

  const ask = useCallback(async (): Promise<UpdateAnswer> => {
    setChecking(true);
    lastAttempt.current = Date.now();
    storeLastAttempt(lastAttempt.current);
    try {
      const view = await api.checkForUpdates();
      const at = Date.now();
      storeLastCheck(at);
      setCheckedAt(at);
      return { view };
    } catch (error) {
      return { error: toAppError(error), offline: !navigator.onLine };
    } finally {
      setChecking(false);
    }
  }, []);

  const check = useCallback(async () => {
    setAnswer(null);
    const next = await ask();
    setAnswer(next);
    // The user is looking at the answer already.
    setAcknowledged(newerVersion(next)?.version ?? null);
  }, [ask]);

  useEffect(() => {
    if (!automatic) return;
    let timer: number | undefined;
    const plan = () => {
      const last = lastAttempt.current;
      const due = last === null ? 0 : last + AUTOMATIC_INTERVAL - Date.now();
      timer = window.setTimeout(
        () => {
          // Without a network there is nothing to ask; `online` plans again.
          if (!navigator.onLine) return;
          void ask().then((next) => {
            if ('view' in next) setAnswer(next);
          });
          plan();
        },
        Math.max(due, FIRST_CHECK_DELAY),
      );
    };
    const replan = () => {
      window.clearTimeout(timer);
      plan();
    };
    plan();
    window.addEventListener('online', replan);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener('online', replan);
    };
  }, [automatic, ask]);

  const setAutomatic = useCallback((on: boolean) => {
    storeAutomatic(on);
    setAutomaticState(on);
  }, []);

  const newer = newerVersion(answer)?.version ?? null;
  const acknowledge = useCallback(() => setAcknowledged(newer), [newer]);
  const later = useCallback(async () => {
    await api.cancelUpdate();
    setAcknowledged(newer);
    setAnswer(null);
  }, [newer]);

  return {
    checking,
    answer,
    checkedAt,
    check,
    automatic,
    setAutomatic,
    install,
    announced: install.kind === 'idle' && newer !== acknowledged ? newer : null,
    acknowledge,
    later,
  };
}
