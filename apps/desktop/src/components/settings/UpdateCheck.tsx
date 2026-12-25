import { useRef } from 'react';

import { api, errorMessage, toAppError } from '../../api/client';
import type { AppInfo, InstallView, UpdateView } from '../../api/types';
import type { UpdateAnswer, UpdatesState } from '../../api/useUpdates';
import { useI18n, type I18n } from '../../i18n';
import { absolute, relative, useNow } from '../../lib/time';
import { SettingSwitch } from '../../vie/VieSettingsFields';
import { Button, Disclosure, useToast } from '../ui';

function answerText(i18n: I18n, answer: UpdateAnswer): string {
  if ('error' in answer) {
    return answer.offline ? i18n.t('settings.updates.offline') : errorMessage(i18n, answer.error);
  }
  const { view } = answer;
  if (view.kind !== 'newer') return i18n.t(`settings.updates.${view.kind}`);
  return i18n.t(view.prerelease ? 'settings.updates.newerTrial' : 'settings.updates.newer', {
    version: view.version,
  });
}

/** What the screen says now: the installation has the word once it has begun. */
function statusText(i18n: I18n, answer: UpdateAnswer | null, install: InstallView): string {
  switch (install.kind) {
    case 'ready':
    case 'installing':
      return i18n.t(`settings.updates.${install.kind}`);
    case 'failed':
      return i18n.t(`settings.updates.failed.${install.reason}`);
    default:
      return answer ? answerText(i18n, answer) : '';
  }
}

function Download({ install }: { install: Extract<InstallView, { kind: 'downloading' }> }) {
  const { t, size } = useI18n();
  const { received, total } = install;
  return (
    <div className="update-download">
      <progress
        className="update-progress"
        aria-label={t('settings.updates.downloading')}
        max={total ?? undefined}
        value={total === null ? undefined : received}
      />
      <p className="vset-hint tnum">
        {total === null
          ? size(received)
          : t('settings.updates.progress', { received: size(received), total: size(total) })}
      </p>
    </div>
  );
}

/** Scrolls in its own box, so the keyboard has to reach it. */
function Notes({ text, label }: { text: string; label: string }) {
  return (
    // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
    <p className="update-notes" role="region" aria-label={label} tabIndex={0}>
      {text}
    </p>
  );
}

interface OfferProps {
  /** `null` when only the installation is known, for example after the window was reloaded. */
  found: Extract<UpdateView, { kind: 'newer' }> | null;
  info: AppInfo;
  install: InstallView;
  onLater: () => Promise<void>;
}

/** A newer version, from what is new in it to the moment its installer takes over. */
function Offer({ found, info, install, onLater }: OfferProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const ref = useRef<HTMLDivElement>(null);
  const version = install.kind === 'idle' ? found?.version : install.version;
  // The pressed button gives way to the next step, so the focus moves to what surrounds both.
  const run = (action: () => Promise<unknown>) => () => {
    ref.current?.focus();
    action().catch((error: unknown) => show(errorMessage(i18n, toAppError(error))));
  };
  const download = run(api.downloadUpdate);
  const later = (
    <Button variant="ghost" onClick={run(onLater)}>
      {t('settings.updates.later')}
    </Button>
  );

  const step = () => {
    if (info.updates !== 'available') {
      return (
        <>
          <p className="settings-answer">{t(`settings.updates.${info.updates}`)}</p>
          <div className="settings-pages">
            <Button onClick={run(() => api.openProjectPage('releaseNotes'))}>
              {t('settings.updates.openReleases')}
            </Button>
            {later}
          </div>
        </>
      );
    }
    switch (install.kind) {
      case 'idle':
        return (
          <div className="settings-pages">
            <Button variant="primary" onClick={download}>
              {t('settings.updates.download')}
            </Button>
            {later}
          </div>
        );
      case 'downloading':
        return (
          <>
            <Download install={install} />
            <Button onClick={run(api.cancelUpdate)}>{t('common.cancel')}</Button>
          </>
        );
      case 'ready':
        return (
          <div className="settings-pages">
            <Button variant="primary" onClick={run(api.installUpdate)}>
              {t('settings.updates.install')}
            </Button>
            {later}
          </div>
        );
      case 'installing':
        return null;
      case 'failed':
        return (
          <div className="settings-pages">
            <Button onClick={download}>{t('common.retry')}</Button>
            {later}
          </div>
        );
    }
  };

  return (
    <div
      ref={ref}
      role="group"
      tabIndex={-1}
      aria-label={t('settings.updates.offer', { version: version ?? '' })}
      className="update-offer"
    >
      <dl className="about-facts">
        <dt>{t('settings.updates.current')}</dt>
        <dd className="tnum">{info.version}</dd>
        <dt>{t('settings.updates.new')}</dt>
        <dd className="tnum">{version}</dd>
      </dl>
      {step()}
      {found?.notes && (
        <Disclosure summary={t('settings.about.releaseNotes')}>
          <Notes text={found.notes} label={t('settings.about.releaseNotes')} />
        </Disclosure>
      )}
    </div>
  );
}

/** Newer versions of Klauvie: whether there is one, and installing it when the user wants to. */
export function UpdateCheck({ updates, info }: { updates: UpdatesState; info: AppInfo | null }) {
  const i18n = useI18n();
  const { t } = i18n;
  const now = useNow();
  const checkRef = useRef<HTMLButtonElement>(null);
  const { checking, answer, checkedAt, install } = updates;
  const found = answer && 'view' in answer && answer.view.kind === 'newer' ? answer.view : null;
  const busy = install.kind !== 'idle' && install.kind !== 'failed';
  const later = async () => {
    await updates.later();
    checkRef.current?.focus();
  };

  return (
    <div className="vset-group settings-action">
      <h3 className="vset-legend">{t('settings.updates.title')}</h3>
      <p className="vset-hint">{t('settings.updates.hint')}</p>
      <SettingSwitch
        checked={updates.automatic}
        onChange={updates.setAutomatic}
        label={t('settings.updates.automatic')}
        hint={t('settings.updates.automaticHint')}
      />
      <Button ref={checkRef} disabled={checking || busy} onClick={() => void updates.check()}>
        {t(checking ? 'settings.updates.checking' : 'settings.updates.check')}
      </Button>
      <p className="settings-answer" role="status">
        {statusText(i18n, answer, install)}
      </p>
      {info && (found || install.kind !== 'idle') && (
        <Offer found={found} info={info} install={install} onLater={later} />
      )}
      <p className="vset-hint">
        {checkedAt === null ? (
          t('settings.updates.never')
        ) : (
          <time dateTime={new Date(checkedAt).toISOString()} title={absolute(i18n, checkedAt)}>
            {t('settings.updates.last', { when: relative(i18n, checkedAt, now) })}
          </time>
        )}
      </p>
    </div>
  );
}
