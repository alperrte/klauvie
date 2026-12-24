import { useEffect } from 'react';

import type { DashboardView } from '../api/types';
import { useLiveNotice } from '../api/useLiveNotice';
import { useI18n } from '../i18n';
import { announcer } from './announcer';
import { useVieSettings } from './settings';
import { stillCurrent } from './voiceQueue';

/** Gives Vie's voice the live notices while the app's shell is mounted, whatever screen is open. */
export function useAnnouncements(view: DashboardView | null): void {
  const { locale } = useI18n();
  const { voice } = useVieSettings();
  useEffect(() => announcer.configure({ enabled: voice, locale }), [voice, locale]);
  useEffect(() => {
    if (view) announcer.retain((notice) => stillCurrent(notice, view));
  }, [view]);
  useLiveNotice((notice) => announcer.add(notice));
  useEffect(() => () => announcer.reset(), []);
}
