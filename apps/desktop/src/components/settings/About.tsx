import { useState } from 'react';
import { SquareArrowOutUpRight } from 'lucide-react';

import { api, errorMessage, toAppError } from '../../api/client';
import type { ProjectPage } from '../../api/types';
import type { UpdatesState } from '../../api/useUpdates';
import { Clover } from '../../assets/brand/Clover';
import { useI18n } from '../../i18n';
import { Button, Disclosure, PaperSays, PaperSlip, useToast } from '../ui';
import { ReadFailed } from './ReadFailed';
import { UpdateCheck } from './UpdateCheck';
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

const PAGES: readonly ProjectPage[] = ['releaseNotes', 'repository', 'newIssue'];

function ProjectPages() {
  const i18n = useI18n();
  const { show } = useToast();
  const open = (page: ProjectPage) =>
    api
      .openProjectPage(page)
      .catch((error: unknown) => show(errorMessage(i18n, toAppError(error))));
  return (
    <div className="vset-group">
      <h3 className="vset-legend">{i18n.t('settings.about.links')}</h3>
      <p className="vset-hint">{i18n.t('settings.about.linksHint')}</p>
      <div className="settings-pages">
        {PAGES.map((page) => (
          <Button key={page} icon={SquareArrowOutUpRight} onClick={() => void open(page)}>
            {i18n.t(`settings.about.${page}`)}
          </Button>
        ))}
      </div>
    </div>
  );
}

/** What this copy of Klauvie is, whether a newer one exists, and the licences in it. */
export function About({ updates }: { updates: UpdatesState }) {
  const { t } = useI18n();
  const { value: info, failed, retry } = useStored(api.appInfo);
  const [noticesOpen, setNoticesOpen] = useState(false);
  return (
    <div className="settings-group vset">
      <div className="vset-group settings-facts">
        <div className="about-brand">
          <Clover size={56} className="about-clover" />
          <h3 className="about-name">Klauvie</h3>
          <div lang="en">
            <PaperSlip tone="peach">
              <PaperSays>{t('onboarding.welcome.slogan')}</PaperSays>
            </PaperSlip>
          </div>
        </div>
        <p>{t('settings.about.body')}</p>
        {info && (
          <dl className="about-facts">
            <dt>{t('settings.about.version')}</dt>
            <dd className="tnum">{info.version}</dd>
            <dt>{t('settings.about.channel')}</dt>
            <dd>{t(`settings.about.channel.${info.channel}`)}</dd>
          </dl>
        )}
        {failed && <ReadFailed text={t('settings.about.failed')} onRetry={retry} />}
      </div>
      <UpdateCheck updates={updates} info={info} />
      <ProjectPages />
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
