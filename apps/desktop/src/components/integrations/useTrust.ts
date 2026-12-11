// Panel trust state (DESKTOP.md "PanelTrust"). Every response replaces the previous view.
import { useCallback, useEffect, useRef, useState } from 'react';

import { api, errorMessage, toAppError } from '../../api/client';
import type { SessionView, Surface, TrustView } from '../../api/types';

/** A running connection check is polled until it settles; the backend bounds its duration. */
export const CHECK_POLL_MS = 500;

export interface TrustState {
  trust: TrustView | null;
  error: string | null;
  reload: () => Promise<void>;
  /** Runs a trust command and shows its view. Returns the error message, if any. */
  apply: (request: () => Promise<TrustView>) => Promise<string | null>;
}

export function useTrust(): TrustState {
  const [trust, setTrust] = useState<TrustView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const mounted = useRef(true);

  const apply = useCallback(async (request: () => Promise<TrustView>) => {
    try {
      const next = await request();
      if (mounted.current) {
        setTrust(next);
        setError(null);
      }
      return null;
    } catch (thrown) {
      const message = errorMessage(toAppError(thrown));
      if (mounted.current) setError(message);
      return message;
    }
  }, []);

  const reload = useCallback(async () => {
    await apply(api.panelTrust);
  }, [apply]);

  useEffect(() => {
    mounted.current = true;
    api.panelTrust().then(
      (next) => {
        if (!mounted.current) return;
        setTrust(next);
        setError(null);
      },
      (thrown: unknown) => {
        if (mounted.current) setError(errorMessage(toAppError(thrown)));
      },
    );
    return () => {
      mounted.current = false;
    };
  }, []);

  const checking = trust?.candidates.some((candidate) => candidate.health === 'checking') ?? false;
  useEffect(() => {
    if (!checking) return;
    const timer = window.setInterval(() => void reload(), CHECK_POLL_MS);
    return () => window.clearInterval(timer);
  }, [checking, reload]);

  return { trust, error, reload, apply };
}

/** The declared surface of an approved configuration. A declaration, never a domain fact. */
export function declaredSurface(trust: TrustView | null) {
  const surfaces = new Map<string, Surface>();
  for (const record of trust?.records ?? []) {
    if (record.surface)
      surfaces.set(`${record.provider}:${record.configurationId}`, record.surface);
  }
  return (session: SessionView): Surface | undefined =>
    session.configurationId === null
      ? undefined
      : surfaces.get(`${session.provider}:${session.configurationId}`);
}
