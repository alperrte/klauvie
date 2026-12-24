import { useState } from 'react';

import { useI18n } from '../i18n';
import {
  VIE_EGG_DEMOS,
  VIE_INTERACTION_DEMOS,
  VIE_MAIN_DEMOS,
  requestVieDemo,
  useVieDemoAvailable,
  type DemoResult,
  type VieDemo,
} from './preview';

const GROUPS = [
  { key: 'main', demos: VIE_MAIN_DEMOS },
  { key: 'eggs', demos: VIE_EGG_DEMOS },
  { key: 'interactions', demos: VIE_INTERACTION_DEMOS },
] as const;

/**
 * "Try the animations" (KL-014G.1 §8): every main animation, Easter egg and interaction on one
 * press each. The desk Vie plays it; nothing is sent, saved or turned into a notification. The
 * panel around it carries the title.
 */
export function VieDemoList({ reduced }: { reduced: boolean }) {
  const { t } = useI18n();
  const available = useVieDemoAvailable();
  const [last, setLast] = useState<{ demo: VieDemo; result: DemoResult } | null>(null);

  const status = (() => {
    if (!last) return '';
    const name = t(`vieSettings.demo.${last.demo}`);
    switch (last.result) {
      case 'started':
        return t('vieSettings.demo.started', { name });
      case 'busy':
        return t('vieSettings.demo.busy');
      case 'noRoom':
        return t('vieSettings.demo.noRoom', { name });
      default:
        return t('vieSettings.demo.unavailable');
    }
  })();

  return (
    <div className="vset-group">
      <p className="vset-hint">{t('vieSettings.demo.hint')}</p>
      {!available ? (
        <p className="vset-hint vset-note">{t('vieSettings.demo.unavailable')}</p>
      ) : reduced ? (
        <p className="vset-hint vset-note">{t('vieSettings.demo.reduced')}</p>
      ) : null}
      {GROUPS.map(({ key, demos }) => (
        <div key={key} className="vset-demo-group">
          <h3 className="vset-sublegend">{t(`vieSettings.demo.${key}`)}</h3>
          <ul className="vset-chips">
            {demos.map((demo) => (
              <li key={demo}>
                <button
                  type="button"
                  className="vset-chip"
                  aria-disabled={!available || undefined}
                  onClick={() => {
                    if (!available) return;
                    setLast({ demo, result: requestVieDemo(demo) });
                  }}
                >
                  <span className="vset-chip-code" aria-hidden="true">
                    {demo.slice(0, 3)}
                  </span>
                  {t(`vieSettings.demo.${demo}`)}
                </button>
              </li>
            ))}
          </ul>
        </div>
      ))}
      <p className="vset-hint vset-status" role="status" aria-live="polite">
        {status}
      </p>
    </div>
  );
}
