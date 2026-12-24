import { useEffect, useId } from 'react';
import { Check, CircleHelp, Minus, RefreshCw, TriangleAlert, type LucideIcon } from 'lucide-react';

import { errorMessage } from '../../../api/client';
import type { EnvironmentView, ProviderId } from '../../../api/types';
import { useI18n, type I18n } from '../../../i18n';
import { CLIPS } from '../../../vie/director';
import { PROVIDERS } from '../../integrations/connection';
import { Button, Icon, PaperSays, PaperSlip, PROVIDER_NAME, ProviderMark } from '../../ui';
import { hookPresence, isFound, providerParts, type Finding } from '../../integrations/findings';
import type { StepProps } from '../Onboarding';
import { setProviderChoice, useProviderChoice } from '../providerChoice';
import { StepActions } from '../StepActions';
import { useEnvironment, type EnvironmentScan } from '../../integrations/useEnvironment';

/** How sure each answer is. "Undetermined" is never shown as "not found". */
const SIGNS: Record<Finding, { icon: LucideIcon; tone: 'good' | 'none' | 'care' }> = {
  found: { icon: Check, tone: 'good' },
  current: { icon: Check, tone: 'good' },
  installed: { icon: Check, tone: 'good' },
  notFound: { icon: Minus, tone: 'none' },
  missing: { icon: Minus, tone: 'none' },
  absent: { icon: Minus, tone: 'none' },
  outdated: { icon: TriangleAlert, tone: 'care' },
  broken: { icon: TriangleAlert, tone: 'care' },
  unreadable: { icon: CircleHelp, tone: 'care' },
  undetermined: { icon: CircleHelp, tone: 'care' },
};

/** Step 3: Vie looks around the computer; the user picks what Klauvie should watch. */
export function Providers({ flow, vie }: StepProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const { phase, director } = vie;
  const look = useEnvironment();
  const { environment, scanning } = look;
  const stored = useProviderChoice();
  const found = environment ? PROVIDERS.filter((item) => isFound(environment, item)) : [];
  const chosen = stored ?? found;

  // Vie thinks only for as long as the scan really runs, then looks around.
  useEffect(() => {
    if (phase !== 'ready') return;
    director.current?.react(
      scanning ? [CLIPS.thinkIn, CLIPS.thinkHold, CLIPS.thinkOut] : ['A07_Idle_Look'],
    );
  }, [phase, scanning, director]);

  const toggle = (provider: ProviderId) =>
    setProviderChoice(PROVIDERS.filter((item) => (item === provider) !== chosen.includes(item)));
  // Skipped or not, the later steps go by what is ticked here. An empty board stays "not picked yet".
  const keepAnd = (leave: () => void) => () => {
    if (chosen.length > 0) setProviderChoice(chosen);
    leave();
  };

  return (
    <>
      <div className="onb-intro">
        <h1 className="onb-title" tabIndex={-1}>
          {t('onboarding.providers.title')}
        </h1>
        <p>{t('onboarding.providers.body')}</p>
      </div>
      <div className="onb-found" aria-live="polite">
        <PaperSlip tone="peach">
          <PaperSays>{summary(i18n, look, found)}</PaperSays>
        </PaperSlip>
      </div>
      <div className="onb-board" aria-busy={scanning}>
        <fieldset className="onb-tools">
          <legend className="sr-only">{t('onboarding.providers.choice')}</legend>
          {PROVIDERS.map((provider) => (
            <Tool
              key={provider}
              provider={provider}
              look={look}
              checked={chosen.includes(provider)}
              onToggle={() => toggle(provider)}
            />
          ))}
        </fieldset>
        <div className="onb-around">
          {look.error ? null : (
            <dl>
              <Fact label="VS Code" look={look} read={(view) => view.vsCode} />
              <Fact label="Klauvie Bridge" look={look} read={(view) => view.bridge} />
            </dl>
          )}
          <p className="onb-scan-error" role="status">
            {look.error ? errorMessage(i18n, look.error) : null}
          </p>
          <Button variant="ghost" icon={RefreshCw} onClick={look.scan}>
            {t('onboarding.rescan')}
          </Button>
        </div>
      </div>
      <div className="onb-floor onb-footer">
        <StepActions
          flow={{ ...flow, next: keepAnd(flow.next), skipStep: keepAnd(flow.skipStep) }}
          nextLabel={t('onboarding.next')}
          skippable
          unfinished={chosen.length === 0}
        />
      </div>
    </>
  );
}

/** Vie's one sentence about what it saw. */
function summary({ t }: I18n, look: EnvironmentScan, found: readonly ProviderId[]): string {
  const { environment, error, scanning, unchanged } = look;
  if (scanning) return t('onboarding.providers.scanning');
  if (error || !environment) return t('onboarding.providers.failed');
  if (unchanged) return t('onboarding.providers.unchanged');
  if (found.length > 1) return t('onboarding.providers.foundBoth');
  if (found.length === 1) {
    return t('onboarding.providers.foundOne', { provider: PROVIDER_NAME[found[0]!] });
  }
  const unsure = PROVIDERS.some((item) =>
    Object.values(providerParts(environment, item)).includes('undetermined'),
  );
  return t(unsure ? 'onboarding.providers.unsure' : 'onboarding.providers.foundNone');
}

interface ToolProps {
  provider: ProviderId;
  look: EnvironmentScan;
  checked: boolean;
  onToggle: () => void;
}

/** One provider's half of the board. The whole half is its checkbox. */
function Tool({ provider, look, checked, onToggle }: ToolProps) {
  const { t } = useI18n();
  const id = useId();
  return (
    <div className="onb-tool">
      <input
        type="checkbox"
        aria-labelledby={`${id}-name`}
        aria-describedby={`${id}-facts`}
        checked={checked}
        onChange={onToggle}
      />
      <div className="onb-tool-name">
        <ProviderMark provider={provider} size={40} />
        <span id={`${id}-name`}>{PROVIDER_NAME[provider]}</span>
        <span className="onb-check" aria-hidden="true">
          <Icon icon={Check} size={16} />
        </span>
      </div>
      <dl id={`${id}-facts`}>
        <Fact
          label={t('onboarding.providers.program')}
          look={look}
          read={(view) => providerParts(view, provider).program}
        />
        <Fact
          label={t('onboarding.providers.extension')}
          look={look}
          read={(view) => providerParts(view, provider).extension}
        />
        <Fact
          label={t('onboarding.providers.hook')}
          look={look}
          read={(view) => hookPresence(view, provider)}
        />
      </dl>
    </div>
  );
}

interface FactProps {
  label: string;
  look: EnvironmentScan;
  read: (environment: EnvironmentView) => Finding;
}

function Fact({ label, look: { environment, scanning }, read }: FactProps) {
  const { t } = useI18n();
  const waiting = !environment && scanning;
  const finding = environment ? read(environment) : 'undetermined';
  const { icon, tone } = SIGNS[finding];
  return (
    <div className="onb-fact" data-tone={waiting ? 'none' : tone}>
      <dt>{label}</dt>
      <dd>
        {waiting ? null : <Icon icon={icon} size={16} />}
        {t(waiting ? 'onboarding.finding.waiting' : `onboarding.finding.${finding}`)}
      </dd>
    </div>
  );
}
