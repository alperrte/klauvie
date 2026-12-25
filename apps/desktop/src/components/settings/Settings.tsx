import { Clapperboard } from 'lucide-react';
import { useId, useLayoutEffect, useRef, type ReactNode } from 'react';

import type { UpdatesState } from '../../api/useUpdates';
import { useI18n } from '../../i18n';
import {
  VieActivityField,
  VieFlagSwitch,
  VieNicknameField,
  VoiceControls,
} from '../../vie/VieSettingsFields';
import { Integrations } from '../integrations/Integrations';
import type { TrustState } from '../integrations/useTrust';
import { Button } from '../ui';
import { About } from './About';
import { LanguageField } from './LanguageField';
import { LimitNoticesField } from './LimitNoticesField';
import { Privacy } from './Privacy';
import { SETTINGS_SECTIONS, type SettingsSection } from './sections';

export interface SettingsProps {
  section: SettingsSection;
  onSection: (section: SettingsSection) => void;
  trust: TrustState;
  updates: UpdatesState;
  onRestartSetup: () => Promise<void>;
  /** Opens the Sessions screen with the animation previews next to the desk Vie. */
  onTryAnimations: () => void;
}

function General() {
  return (
    <div className="settings-group vset">
      <LanguageField />
      <div className="vset-group">
        <VieFlagSwitch flag="reducedMotion" />
      </div>
    </div>
  );
}

function VieSection({ onTryAnimations }: Pick<SettingsProps, 'onTryAnimations'>) {
  const { t } = useI18n();
  const tryHintId = useId();
  return (
    <div className="settings-group vset">
      <VieNicknameField />
      <VieActivityField />
      <div className="vset-group">
        <VieFlagSwitch flag="threeD" />
        <VieFlagSwitch flag="mouseTracking" />
        <VieFlagSwitch flag="easterEggs" />
      </div>
      <div className="vset-group settings-action">
        <Button icon={Clapperboard} aria-describedby={tryHintId} onClick={onTryAnimations}>
          {t('vieSettings.demo.title')}
        </Button>
        <p id={tryHintId} className="vset-hint">
          {t('settings.tryHint')}
        </p>
      </div>
    </div>
  );
}

function NotificationSection({ onSection }: Pick<SettingsProps, 'onSection'>) {
  const { t } = useI18n();
  return (
    <div className="settings-group vset">
      <div className="vset-group">
        <VieFlagSwitch flag="voice" />
        <VoiceControls />
      </div>
      <LimitNoticesField />
      <div className="vset-group settings-action">
        <h3 className="vset-legend">{t('settings.events.title')}</h3>
        <p className="vset-hint">{t('settings.events.hint')}</p>
        <Button onClick={() => onSection('integrations')}>{t('settings.events.action')}</Button>
      </div>
    </div>
  );
}

/**
 * The Settings screen (KL-015D): one section at a time beside the list of all six. Every change
 * applies at once and is kept on this computer.
 */
export function Settings({
  section,
  onSection,
  trust,
  updates,
  onRestartSetup,
  onTryAnimations,
}: SettingsProps) {
  const { t } = useI18n();
  const titleId = useId();
  const rootRef = useRef<HTMLDivElement>(null);
  // Another section starts at its top, not where the last one was scrolled to.
  useLayoutEffect(() => {
    const scroller = rootRef.current?.closest('.scroller');
    if (scroller) scroller.scrollTop = 0;
  }, [section]);

  const content: Record<SettingsSection, () => ReactNode> = {
    general: () => <General />,
    vie: () => <VieSection onTryAnimations={onTryAnimations} />,
    notifications: () => <NotificationSection onSection={onSection} />,
    integrations: () => <Integrations state={trust} onRestartSetup={onRestartSetup} />,
    privacy: () => <Privacy />,
    about: () => <About updates={updates} />,
  };

  return (
    <div ref={rootRef} className="settings">
      <nav aria-label={t('settings.sections')} className="settings-nav">
        <ul>
          {SETTINGS_SECTIONS.map((value) => (
            <li key={value}>
              <button
                type="button"
                className="settings-nav-item"
                aria-current={value === section ? 'true' : undefined}
                onClick={() => onSection(value)}
              >
                {t(`settings.${value}`)}
              </button>
            </li>
          ))}
        </ul>
      </nav>
      <section aria-labelledby={titleId} className="settings-section">
        <h2 id={titleId} className="settings-title">
          {t(`settings.${section}`)}
        </h2>
        {content[section]()}
      </section>
    </div>
  );
}
