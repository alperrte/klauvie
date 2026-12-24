import { useId, type ReactNode } from 'react';
import { Puzzle, type LucideIcon } from 'lucide-react';

import { errorMessage } from '../../../api/client';
import type { AppError, BridgePresence, ProviderId } from '../../../api/types';
import { Clover } from '../../../assets/provisional/Clover';
import { useI18n } from '../../../i18n';
import { isOutdated, type BridgeSetup } from '../../integrations/useBridgeSetup';
import { Button, Disclosure, Icon, PROVIDER_NAME, ProviderMark } from '../../ui';
import type { ConnectionPart, ConnectionParts } from '../connectionParts';

export type HookPart = Extract<ConnectionPart, { kind: 'hook' }>;

/** One hook at a time: asked for by its row, changed only once the dialog was confirmed. */
export interface HookSetup {
  failure: { provider: ProviderId; error: AppError } | null;
  prepare: (part: HookPart) => void;
}

interface Setups {
  hook: HookSetup;
  bridge: BridgeSetup;
}

interface GroupProps {
  group: keyof ConnectionParts;
  icon: LucideIcon;
  parts: readonly ConnectionPart[];
  setups: Setups;
}

export function Group({ group, icon, parts, setups }: GroupProps) {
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
          <Part
            key={part.kind === 'hook' ? part.provider : part.kind}
            part={part}
            setups={setups}
          />
        ))}
      </ul>
    </section>
  );
}

function Part({ part, setups }: { part: ConnectionPart; setups: Setups }) {
  return part.kind === 'bridge' ? (
    <BridgeRow state={part.state} setup={setups.bridge} />
  ) : (
    <HookRow part={part} setup={setups.hook} />
  );
}

/** What is known about the extension beyond being installed: only an answer counts as connected. */
function bridgeState(state: BridgePresence, { targets, connected, updated }: BridgeSetup) {
  if (state === 'missing' && targets.length === 0) return 'noEditor';
  if (state !== 'current') return state;
  if (updated) return 'updated';
  if (connected === null) return state;
  return connected ? 'connected' : 'waiting';
}

function BridgeRow({ state, setup }: { state: BridgePresence; setup: BridgeSetup }) {
  const i18n = useI18n();
  const { t } = i18n;
  const { targets, error, ask } = setup;
  const shown = bridgeState(state, setup);
  const reload = shown === 'waiting' || shown === 'updated';
  const name = 'Klauvie Bridge';
  return (
    <Row
      mark={<Icon icon={Puzzle} size={20} />}
      name={name}
      tag={t('onboarding.connections.optional')}
      state={t(`onboarding.connections.bridge.${shown}`)}
      detail={
        reload
          ? t('onboarding.connections.reloadDetail')
          : state === 'missing' || state === 'outdated'
            ? t('onboarding.connections.bridgeDetail')
            : null
      }
      action={
        targets.length > 0 ? (
          <Button onClick={ask}>
            {t(targets.some(isOutdated) ? 'bridge.update' : 'bridge.add')}
            <span className="sr-only">: {name}</span>
          </Button>
        ) : null
      }
      error={error ? errorMessage(i18n, error) : null}
    />
  );
}

function HookRow({ part, setup }: { part: HookPart; setup: HookSetup }) {
  const i18n = useI18n();
  const { t } = i18n;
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
