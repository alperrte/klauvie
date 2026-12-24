import { useId } from 'react';

import type { ConnectionStatus, EnvironmentView, ProviderId } from '../../api/types';
import { useI18n } from '../../i18n';
import { cn } from '../../lib/cn';
import { Icon, PROVIDER_NAME, ProviderMark } from '../ui';
import type { Entry, ProviderGroup } from './connection';
import { EntryBody } from './EntryBody';
import { providerParts } from './findings';
import { More } from './More';
import { SCOPE_KEY, STATUS } from './status';
import type { TrustRun } from './useTrustRun';

function StatePill({ state }: { state: ConnectionStatus }) {
  const { t } = useI18n();
  const { icon, tone } = STATUS[state];
  return (
    <span className={cn('intg-pill', `intg-pill-${state}`)}>
      <Icon icon={icon} size={15} className={cn('intg-pill-icon', tone)} />
      {t(`integrations.state.${state}`)}
    </span>
  );
}

/** Which parts of a provider are on this computer; `unknown` when a part could not be looked at. */
function installedParts(environment: EnvironmentView, provider: ProviderId) {
  const { program, extension } = providerParts(environment, provider);
  if (program === 'found') return extension === 'found' ? 'both' : 'program';
  if (extension === 'found') return 'extension';
  return program === 'undetermined' || extension === 'undetermined' ? 'unknown' : 'none';
}

function OtherConfigurations({ others, actions }: { others: Entry[]; actions: TrustRun }) {
  const { t } = useI18n();
  if (others.length === 0) return null;
  return (
    <More
      summary={
        <>
          {t('integrations.others')} <span className="sec-count tnum">{others.length}</span>
        </>
      }
    >
      <ul className="intg-others">
        {others.map((entry) => (
          <li key={entry.configurationId} className="intg-other">
            <div className="intg-other-head">
              <p className="intg-other-name">
                {entry.scope ? t(SCOPE_KEY[entry.scope]) : t('common.unknown')}
                <span className="mono-text intg-dir">{entry.directory}</span>
              </p>
              <StatePill state={entry.state} />
            </div>
            <EntryBody entry={entry} actions={actions} />
          </li>
        ))}
      </ul>
    </More>
  );
}

interface ProviderCardProps extends ProviderGroup {
  /** What is installed here; null while that is not known. */
  environment: EnvironmentView | null;
  actions: TrustRun;
}

/** One provider: whether it is installed, whether it is connected and what it may do. */
export function ProviderCard({
  provider,
  state,
  main,
  others,
  environment,
  actions,
}: ProviderCardProps) {
  const { t } = useI18n();
  const titleId = useId();
  return (
    <article
      className="intg-card"
      aria-labelledby={titleId}
      aria-busy={state === 'checking' || undefined}
    >
      <header className="intg-head">
        <ProviderMark provider={provider} size={24} />
        <div className="intg-who">
          <h2 id={titleId} className="intg-title">
            {PROVIDER_NAME[provider]}
          </h2>
          {environment && (
            <p className="intg-sub">
              {t(`integrations.installed.${installedParts(environment, provider)}`)}
            </p>
          )}
        </div>
        <StatePill state={state} />
      </header>
      {main ? (
        <EntryBody key={main.configurationId} entry={main} actions={actions} />
      ) : (
        <p className="intg-status">
          {t(state === 'undetermined' ? 'integrations.unreadable' : 'integrations.notFound', {
            provider: PROVIDER_NAME[provider],
          })}
        </p>
      )}
      <OtherConfigurations others={others} actions={actions} />
    </article>
  );
}
