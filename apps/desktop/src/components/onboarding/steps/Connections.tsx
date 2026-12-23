import { useEffect, useId, type ReactNode } from 'react';
import { Check, CircleHelp, Minus, Puzzle, RefreshCw, type LucideIcon } from 'lucide-react';

import { errorMessage } from '../../../api/client';
import { Clover } from '../../../assets/provisional/Clover';
import { useI18n, type I18n } from '../../../i18n';
import { CLIPS } from '../../../vie/director';
import { PROVIDERS } from '../../integrations/connection';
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
import { isFound } from '../findings';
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

/** Step 4: what is in place for a connection and what is not. It shows; it installs nothing. */
export function Connections({ flow, vie }: StepProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const { phase, director } = vie;
  const look = useEnvironment();
  const { environment, error, scanning } = look;
  const stored = useProviderChoice();
  const chosen =
    stored ?? (environment ? PROVIDERS.filter((item) => isFound(environment, item)) : null);
  const none = chosen?.length === 0;
  const parts = environment && chosen ? connectionParts(environment, chosen) : null;
  const complete =
    !none && !error && parts !== null && !parts.missing.length && !parts.unknown.length;
  const looked = environment !== null;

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
          <PaperSays>{note(i18n, look, none ? null : parts)}</PaperSays>
        </PaperSlip>
      </div>
      <div className="onb-list" aria-busy={scanning}>
        {none ? (
          <NoProviders flow={flow} />
        ) : (
          <>
            {parts
              ? GROUPS.map(({ group, icon }) => (
                  <Group key={group} group={group} icon={icon} parts={parts[group]} />
                ))
              : null}
            <p className="onb-scan-error" role="status">
              {error ? errorMessage(i18n, error) : null}
            </p>
            <div className="onb-list-foot">
              <p>
                {t('onboarding.connections.readOnly')}{' '}
                {parts && needsHook(parts) ? t('onboarding.connections.later') : null}
              </p>
              <Button variant="ghost" icon={RefreshCw} onClick={look.scan}>
                {t('onboarding.rescan')}
              </Button>
            </div>
          </>
        )}
      </div>
      <div className="onb-floor onb-footer">
        <StepActions flow={flow} nextLabel={t('onboarding.next')} unfinished={!complete} />
      </div>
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

/** A hook that Integrations can add or repair today. */
const needsHook = ({ missing }: ConnectionParts) =>
  missing.some(({ state }) => state === 'absent' || state === 'broken');

interface GroupProps {
  group: keyof ConnectionParts;
  icon: LucideIcon;
  parts: readonly ConnectionPart[];
}

function Group({ group, icon, parts }: GroupProps) {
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
          <Part key={part.kind === 'hook' ? part.provider : part.kind} part={part} />
        ))}
      </ul>
    </section>
  );
}

function Part({ part }: { part: ConnectionPart }) {
  const { t } = useI18n();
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
  const { provider, state } = part;
  const name = { provider: PROVIDER_NAME[provider] };
  return (
    <Row
      mark={<ProviderMark provider={provider} size={36} />}
      name={t('onboarding.connections.hookName', name)}
      state={t(`onboarding.connections.hook.${state}`, name)}
      detail={
        state === 'absent' || state === 'broken'
          ? t(`onboarding.connections.hookDetail.${provider}`)
          : null
      }
    />
  );
}

interface RowProps {
  mark: ReactNode;
  name: string;
  tag?: string;
  state: string;
  detail: string | null;
}

function Row({ mark, name, tag, state, detail }: RowProps) {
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
