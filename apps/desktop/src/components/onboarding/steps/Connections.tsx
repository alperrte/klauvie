import { useEffect, useId, useRef, useState, type ReactNode } from 'react';
import { Check, CircleHelp, Minus, Puzzle, RefreshCw, type LucideIcon } from 'lucide-react';

import { api, errorMessage, toAppError } from '../../../api/client';
import type { AppError, ProviderId, SetupPlanView } from '../../../api/types';
import { Clover } from '../../../assets/provisional/Clover';
import { useI18n, type I18n } from '../../../i18n';
import { CLIPS } from '../../../vie/director';
import { SetupDialog } from '../../integrations/SetupDialog';
import {
  Button,
  Disclosure,
  Icon,
  PaperSays,
  PaperSlip,
  PROVIDER_NAME,
  ProviderMark,
} from '../../ui';
import { connectionParts, type ConnectionPart, type ConnectionParts } from '../connectionParts';
import { NoProviders } from '../NoProviders';
import type { StepProps } from '../Onboarding';
import { useProviderChoice } from '../providerChoice';
import { StepActions } from '../StepActions';
import { useEnvironment, type EnvironmentScan } from '../useEnvironment';

const GROUPS: readonly { group: keyof ConnectionParts; icon: LucideIcon }[] = [
  { group: 'missing', icon: Minus },
  { group: 'unknown', icon: CircleHelp },
  { group: 'ready', icon: Check },
];

type HookPart = Extract<ConnectionPart, { kind: 'hook' }>;

/** One hook at a time: asked for by its row, changed only once the dialog was confirmed. */
interface HookSetup {
  failure: { provider: ProviderId; error: AppError } | null;
  prepare: (part: HookPart) => void;
}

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
        look.scan();
        // The row's own button goes away with its hook in place.
        requestAnimationFrame(() => rescan.current?.focus({ preventScroll: true }));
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
                    setup={{ failure, prepare }}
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

interface GroupProps {
  group: keyof ConnectionParts;
  icon: LucideIcon;
  parts: readonly ConnectionPart[];
  setup: HookSetup;
}

function Group({ group, icon, parts, setup }: GroupProps) {
  const { t } = useI18n();
  const id = useId();
  if (parts.length === 0) return null;
  return (
    <section className="onb-group" data-group={group} aria-labelledby={id}>
      <h2 id={id}>
        <Icon icon={icon} size={18} />
        {t(`onboarding.connections.group.${group}`)}
      </h2>
      <ul>
        {parts.map((part) => (
          <Part key={part.kind === 'hook' ? part.provider : part.kind} part={part} setup={setup} />
        ))}
      </ul>
    </section>
  );
}

function Part({ part, setup }: { part: ConnectionPart; setup: HookSetup }) {
  const i18n = useI18n();
  const { t } = i18n;
  if (part.kind === 'bridge') {
    return (
      <Row
        mark={<Icon icon={Puzzle} size={20} />}
        name="Klauvie Bridge"
        tag={t('onboarding.connections.optional')}
        state={t(`onboarding.connections.bridge.${part.state}`)}
        detail={
          part.state === 'missing' || part.state === 'outdated'
            ? t('onboarding.connections.bridgeDetail')
            : null
        }
      />
    );
  }
  const { provider, state, fixable } = part;
  const name = { provider: PROVIDER_NAME[provider] };
  const hook = t('onboarding.connections.hookName', name);
  const failure = setup.failure?.provider === provider ? setup.failure.error : null;
  return (
    <Row
      mark={<ProviderMark provider={provider} size={36} />}
      name={hook}
      state={t(`onboarding.connections.hook.${state}`, name)}
      detail={
        state === 'absent' || state === 'broken'
          ? t(`onboarding.connections.hookDetail.${provider}`)
          : null
      }
      action={
        fixable !== null ? (
          <Button onClick={() => setup.prepare(part)}>
            {t(state === 'broken' ? 'integrations.action.repair' : 'integrations.action.addHook')}
            <span className="sr-only">: {hook}</span>
          </Button>
        ) : null
      }
      error={failure ? errorMessage(i18n, failure) : null}
    />
  );
}

interface RowProps {
  mark: ReactNode;
  name: string;
  tag?: string;
  state: string;
  detail: string | null;
  action?: ReactNode;
  error?: string | null;
}

function Row({ mark, name, tag, state, detail, action = null, error = null }: RowProps) {
  const { t } = useI18n();
  return (
    <li className="onb-part">
      <span className="onb-part-mark">{mark}</span>
      <div className="onb-part-line">
        <h3>
          {name}
          {tag ? <span className="onb-tag">{tag}</span> : null}
        </h3>
        <span className="onb-wire" aria-hidden="true" />
        <Clover size={20} />
      </div>
      <p>{state}</p>
      {error ? (
        <p className="onb-scan-error" role="alert">
          {error}
        </p>
      ) : null}
      {action}
      {detail ? (
        <Disclosure
          summary={
            <>
              {t('onboarding.connections.detail')}
              <span className="sr-only">: {name}</span>
            </>
          }
        >
          <p>{detail}</p>
        </Disclosure>
      ) : null}
    </li>
  );
}
