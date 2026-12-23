import { Clapperboard, Languages } from 'lucide-react';
import { useEffect, useId, useState, type ReactNode } from 'react';

import { api, errorMessage, toAppError } from '../../api/client';
import type { Retention } from '../../api/types';
import {
  LANGUAGE_PREFERENCES,
  setLanguagePreference,
  useI18n,
  useLanguagePreference,
  type LanguagePreference,
} from '../../i18n';
import {
  SettingSwitch,
  VieActivityField,
  VieFlagSwitch,
  VieNicknameField,
  VoiceControls,
} from '../../vie/VieSettingsFields';
import { Button, ConfirmDialog, Icon, Select, useToast, type SelectOption } from '../ui';

const RETENTIONS: readonly Retention[] = ['seven', 'thirty'];
const RETENTION_DAYS: Record<Retention, number> = { seven: 7, thirty: 30 };

/** Language names are written in their own language so they stay readable after a wrong pick. */
function LanguageSelect() {
  const { t } = useI18n();
  const preference = useLanguagePreference();
  const names: Record<LanguagePreference, string> = {
    en: 'English',
    tr: 'Türkçe',
    system: t('language.system'),
  };
  const options = LANGUAGE_PREFERENCES.map((value): SelectOption<LanguagePreference> => ({
    value,
    label: names[value],
    leading: <Icon icon={Languages} size={18} className="text-ink-muted" />,
  }));
  return (
    <Select
      label={t('language.label')}
      options={options}
      value={preference}
      onChange={setLanguagePreference}
    />
  );
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  const titleId = useId();
  return (
    <section className="settings-group vset" aria-labelledby={titleId}>
      <h2 id={titleId} className="settings-title">
        {title}
      </h2>
      {children}
    </section>
  );
}

/**
 * How long finished history is kept, read from and stored in the local database. Going from 30 to
 * 7 days asks first: older history goes at the next cleanup and older backups at once.
 */
function RetentionField() {
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const name = useId();
  const hintId = useId();
  const [value, setValue] = useState<Retention | null>(null);
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);

  // Grows on every retry; the effect reads again each time.
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let active = true;
    api.retention().then(
      (stored) => {
        if (!active) return;
        setValue(stored);
        setFailed(false);
      },
      () => {
        if (active) setFailed(true);
      },
    );
    return () => {
      active = false;
    };
  }, [attempt]);

  const apply = (next: Retention) => {
    setBusy(true);
    api
      .setRetention(next)
      .then(
        () => {
          setValue(next);
          show(t('settings.retention.saved', { count: RETENTION_DAYS[next] }));
        },
        (error: unknown) => show(errorMessage(i18n, toAppError(error))),
      )
      .finally(() => {
        setBusy(false);
        setConfirming(false);
      });
  };
  const choose = (next: Retention) => {
    if (busy || next === value) return;
    if (value !== null && RETENTION_DAYS[next] < RETENTION_DAYS[value]) setConfirming(true);
    else apply(next);
  };

  return (
    <fieldset className="vset-group" aria-describedby={hintId} aria-busy={value === null}>
      <legend className="vset-legend">{t('settings.retention.legend')}</legend>
      <div className="vset-modes settings-two">
        {RETENTIONS.map((retention) => (
          <label key={retention} className="vset-mode">
            <input
              type="radio"
              name={name}
              value={retention}
              checked={value === retention}
              disabled={value === null || busy}
              onChange={() => choose(retention)}
            />
            <span className="vset-mode-name">{t(`settings.retention.${retention}`)}</span>
            <span className="vset-hint">{t(`settings.retention.${retention}Hint`)}</span>
          </label>
        ))}
      </div>
      <p id={hintId} className="vset-hint">
        {t('settings.retention.hint')}
      </p>
      {failed && (
        <p className="vset-hint settings-failed" role="alert">
          {t('settings.retention.failed')}{' '}
          <Button size="sm" variant="ghost" onClick={() => setAttempt((n) => n + 1)}>
            {t('common.retry')}
          </Button>
        </p>
      )}
      {confirming && (
        <ConfirmDialog
          title={t('settings.retention.confirm.title')}
          confirmLabel={t('settings.retention.confirm.action')}
          destructive
          busy={busy}
          onConfirm={() => apply('seven')}
          onCancel={() => setConfirming(false)}
        >
          <p>{t('settings.retention.confirm.body')}</p>
        </ConfirmDialog>
      )}
    </fieldset>
  );
}

/** Whether to be told about plan limits, stored in the local database like the retention. */
function LimitNoticesField() {
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const [value, setValue] = useState<boolean | null>(null);
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let active = true;
    api.usageLimits().then(
      (usage) => {
        if (!active) return;
        setValue(usage.notices);
        setFailed(false);
      },
      () => {
        if (active) setFailed(true);
      },
    );
    return () => {
      active = false;
    };
  }, [attempt]);

  const change = (next: boolean) => {
    setBusy(true);
    api
      .setUsageNotices(next)
      .then(
        () => setValue(next),
        (error: unknown) => show(errorMessage(i18n, toAppError(error))),
      )
      .finally(() => setBusy(false));
  };

  return (
    <div className="vset-group" aria-busy={value === null && !failed}>
      <SettingSwitch
        checked={value ?? false}
        disabled={value === null || busy}
        onChange={change}
        label={t('settings.limits')}
        hint={t('settings.limitsHint')}
      />
      {failed && (
        <p className="vset-hint settings-failed" role="alert">
          {t('settings.limitsFailed')}{' '}
          <Button size="sm" variant="ghost" onClick={() => setAttempt((n) => n + 1)}>
            {t('common.retry')}
          </Button>
        </p>
      )}
    </div>
  );
}

export interface SettingsProps {
  /** Opens the Sessions screen with the animation previews next to the desk Vie. */
  onTryAnimations: () => void;
}

/**
 * The Settings screen (KL-014G.2 §26): General, Vie, Sound and notifications, Animations, History
 * and storage, Accessibility. Every change applies at once; nothing leaves this computer.
 */
export function Settings({ onTryAnimations }: SettingsProps) {
  const { t } = useI18n();
  const tryHintId = useId();
  return (
    <div className="settings">
      <Group title={t('settings.general')}>
        <div className="vset-group">
          <span className="vset-legend" aria-hidden="true">
            {t('language.label')}
          </span>
          <LanguageSelect />
          <p className="vset-hint">{t('settings.languageHint')}</p>
        </div>
      </Group>

      <Group title={t('settings.vie')}>
        <VieNicknameField />
        <VieActivityField />
        <div className="vset-group">
          <VieFlagSwitch flag="threeD" />
        </div>
      </Group>

      <Group title={t('settings.sound')}>
        <div className="vset-group">
          <VieFlagSwitch flag="voice" />
          <VoiceControls />
        </div>
        <LimitNoticesField />
      </Group>

      <Group title={t('settings.animations')}>
        <div className="vset-group">
          <VieFlagSwitch flag="easterEggs" />
          <VieFlagSwitch flag="mouseTracking" />
        </div>
        <div className="vset-group settings-try">
          <Button icon={Clapperboard} aria-describedby={tryHintId} onClick={onTryAnimations}>
            {t('vieSettings.demo.title')}
          </Button>
          <p id={tryHintId} className="vset-hint">
            {t('settings.animations.tryHint')}
          </p>
        </div>
      </Group>

      <Group title={t('settings.storage')}>
        <RetentionField />
      </Group>

      <Group title={t('settings.accessibility')}>
        <div className="vset-group">
          <VieFlagSwitch flag="reducedMotion" />
        </div>
      </Group>
    </div>
  );
}
