import { useEffect, useRef, useState } from 'react';
import { Check, CircleHelp, Minus, RefreshCw, type LucideIcon } from 'lucide-react';

import { api, errorMessage, toAppError } from '../../../api/client';
import type { ProviderId, SetupPlanView } from '../../../api/types';
import { useI18n, type I18n } from '../../../i18n';
import { CLIPS } from '../../../vie/director';
import { BridgeDialog } from '../../integrations/BridgeDialog';
import { SetupDialog } from '../../integrations/SetupDialog';
import { useBridgeSetup } from '../../integrations/useBridgeSetup';
import { Button, PaperSays, PaperSlip } from '../../ui';
import { connectionParts, type ConnectionParts } from '../connectionParts';
import { NoProviders } from '../NoProviders';
import type { StepProps } from '../Onboarding';
import { useProviderChoice } from '../providerChoice';
import { StepActions } from '../StepActions';
import { useEnvironment, type EnvironmentScan } from '../../integrations/useEnvironment';
import { Group, type HookPart, type HookSetup } from './ConnectionRows';

const GROUPS: readonly { group: keyof ConnectionParts; icon: LucideIcon }[] = [
  { group: 'missing', icon: Minus },
  { group: 'unknown', icon: CircleHelp },
  { group: 'ready', icon: Check },
];

/** Step 4: what is in place for a connection and what is not. Missing hooks are added here. */
export function Connections({ flow, vie }: StepProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const { phase, director } = vie;
  const look = useEnvironment();
  const { environment, error, scanning } = look;
  const chosen = useProviderChoice() ?? [];
  const none = chosen.length === 0;
  const parts = environment && !none ? connectionParts(environment, chosen) : null;
  const complete = !error && parts !== null && !parts.missing.length && !parts.unknown.length;
  const looked = environment !== null;
  const [plan, setPlan] = useState<SetupPlanView | null>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<HookSetup['failure']>(null);
  const rescan = useRef<HTMLButtonElement>(null);

  // The row's own button goes away with its part in place.
  const lookAgain = () => {
    look.scan();
    requestAnimationFrame(() => rescan.current?.focus({ preventScroll: true }));
  };
  const bridge = useBridgeSetup(environment, lookAgain);

  const attempt = async (provider: ProviderId, action: () => Promise<void>) => {
    setBusy(true);
    setFailure(null);
    try {
      await action();
    } catch (thrown) {
      setFailure({ provider, error: toAppError(thrown) });
    }
    setBusy(false);
  };
  const prepare = ({ provider, fixable }: HookPart) => {
    // The button stays enabled, or the dialog could not give the focus back to it.
    if (busy || fixable === null) return;
    void attempt(provider, async () => {
      const configuration = { provider, configurationId: fixable };
      setPlan(await api.planProviderSetup(configuration, 'repairHooks'));
    });
  };
  // A plan works once, so the dialog closes whether or not it could be applied. The scan then
  // tells what is there: also after an error, which may have come once the file had changed.
  const confirm = ({ planId, provider }: SetupPlanView) => {
    void attempt(provider, async () => {
      try {
        await api.applyProviderSetup(planId);
      } finally {
        setPlan(null);
        lookAgain();
      }
    });
  };

  // Vie holds its list up once there is something to show on it.
  useEffect(() => {
    if (phase === 'ready' && looked) director.current?.react([CLIPS.review]);
  }, [phase, looked, director]);

  return (
    <>
      <div className="onb-intro">
        <h1 className="onb-title" tabIndex={-1}>
          {t('onboarding.connections.title')}
        </h1>
        <p>{t('onboarding.connections.body')}</p>
      </div>
      <div className="onb-aside" aria-live="polite">
        <PaperSlip tone="lavender">
          <PaperSays>
            {none ? t('onboarding.connections.waiting') : note(i18n, look, parts)}
          </PaperSays>
        </PaperSlip>
      </div>
      <div className="onb-list" aria-busy={scanning}>
        {none ? (
          <NoProviders flow={flow} />
        ) : (
          <>
            {parts
              ? GROUPS.map(({ group, icon }) => (
                  <Group
                    key={group}
                    group={group}
                    icon={icon}
                    parts={parts[group]}
                    setups={{ hook: { failure, prepare }, bridge }}
                  />
                ))
              : null}
            <p className="onb-scan-error" role="status">
              {error ? errorMessage(i18n, error) : null}
            </p>
            <div className="onb-list-foot">
              <p>
                {t('onboarding.connections.asksFirst')}{' '}
                {parts && needsHook(parts) ? t('onboarding.connections.later') : null}
              </p>
              <Button ref={rescan} variant="ghost" icon={RefreshCw} onClick={look.scan}>
                {t('onboarding.rescan')}
              </Button>
            </div>
          </>
        )}
      </div>
      <div className="onb-floor onb-footer">
        <StepActions flow={flow} nextLabel={t('onboarding.next')} unfinished={!complete} />
      </div>
      {plan ? (
        <SetupDialog
          plan={plan}
          busy={busy}
          onConfirm={() => confirm(plan)}
          onCancel={() => setPlan(null)}
        />
      ) : null}
      <BridgeDialog setup={bridge} />
    </>
  );
}

/** Vie's one sentence about the list. */
function note({ t }: I18n, look: EnvironmentScan, parts: ConnectionParts | null): string {
  if (look.scanning) return t('onboarding.providers.scanning');
  if (look.error) return t('onboarding.connections.failed');
  if (!parts) return t('onboarding.connections.waiting');
  if (parts.missing.length) {
    return t('onboarding.connections.missingCount', { count: parts.missing.length });
  }
  return t(
    parts.unknown.length ? 'onboarding.connections.unsure' : 'onboarding.connections.allReady',
  );
}

const needsHook = ({ missing }: ConnectionParts) =>
  missing.some((part) => part.kind === 'hook' && part.fixable !== null);
