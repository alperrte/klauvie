import { useState } from 'react';

import { api } from '../../api/client';
import { useI18n } from '../../i18n';
import { Button, Disclosure } from '../ui';
import { ReadFailed } from './ReadFailed';
import { useStored } from './useStored';

/** A legal text as it was written, never translated. Focusable, so the keyboard can scroll it. */
function LegalText({ label, text }: { label: string; text: string }) {
  return (
    // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
    <pre className="settings-legal" role="region" aria-label={label} tabIndex={0} lang="en">
      {text}
    </pre>
  );
}

/** Read only once they are asked for: they are hundreds of kilobytes. */
function Notices() {
  const { t } = useI18n();
  const { value, failed, retry } = useStored(api.thirdPartyNotices);
  if (failed) return <ReadFailed text={t('settings.about.failed')} onRetry={retry} />;
  return value === null ? null : <LegalText label={t('settings.about.notices')} text={value} />;
}

/** The version, the licence and the notices of the packages in this copy of Klauvie. */
export function About() {
  const { t } = useI18n();
  const { value: info, failed, retry } = useStored(api.appInfo);
  const [noticesOpen, setNoticesOpen] = useState(false);
  return (
    <div className="settings-group vset">
      <div className="vset-group settings-facts">
        <h3 className="vset-legend">
          Klauvie {info && <span className="tnum settings-version">{info.version}</span>}
        </h3>
        <p>{t('settings.about.body')}</p>
        {failed && <ReadFailed text={t('settings.about.failed')} onRetry={retry} />}
      </div>
      {info && (
        <div className="vset-group">
          <Disclosure summary={t('settings.about.license')}>
            <LegalText label={t('settings.about.license')} text={info.license} />
          </Disclosure>
        </div>
      )}
      <div className="vset-group settings-action">
        <h3 className="vset-legend">{t('settings.about.notices')}</h3>
        <p className="vset-hint">{t('settings.about.noticesHint')}</p>
        <Button aria-expanded={noticesOpen} onClick={() => setNoticesOpen((open) => !open)}>
          {t(noticesOpen ? 'settings.about.hideNotices' : 'settings.about.showNotices')}
        </Button>
        {noticesOpen && <Notices />}
      </div>
    </div>
  );
}
