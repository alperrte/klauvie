import { CircleAlert } from 'lucide-react';

import { errorMessage } from '../../api/client';
import { useI18n } from '../../i18n';
import { Button, EmptyState, Icon } from '../ui';
import { BridgeCard } from './BridgeCard';
import { providerGroups } from './connection';
import { ProviderCard } from './ProviderCard';
import { RestartSetup } from './RestartSetup';
import { useEnvironment } from './useEnvironment';
import type { TrustState } from './useTrust';
import { useTrustRun } from './useTrustRun';

interface IntegrationsProps {
  state: TrustState;
  onRestartSetup: () => Promise<void>;
}

/**
 * Integrations (DECISIONS §11, DESKTOP.md "PanelTrust"): one card per provider, then Klauvie
 * Bridge and the way back into the first setup. The user checks a configuration, declares its
 * surface and picks contract-allowed events. A missing or outdated hook is repaired, and a
 * connection removed, only after its dialog was confirmed. Only configuration ids and plan ids
 * leave the UI, never paths.
 */
export function Integrations({ state, onRestartSetup }: IntegrationsProps) {
  const { trust, error, reload } = state;
  const i18n = useI18n();
  const { t } = i18n;
  const actions = useTrustRun(state);
  const scan = useEnvironment();

  if (!trust) {
    return error ? (
      <EmptyState
        title={t('integrations.loadFailed')}
        action={
          <Button size="sm" onClick={() => void reload()}>
            {t('common.retry')}
          </Button>
        }
      >
        {errorMessage(i18n, error)}
      </EmptyState>
    ) : null;
  }

  return (
    <div className="intg">
      <p className="intg-lead">{t('integrations.lead')}</p>
      {trust.loadFailed && (
        <p className="intg-warn" role="alert">
          <Icon icon={CircleAlert} size={16} className="intg-pill-icon text-warning" />
          <span>
            <b>{t('integrations.trustLoadFailed.title')}</b>{' '}
            {t('integrations.trustLoadFailed.body')}
          </span>
        </p>
      )}
      <ul className="intg-providers">
        {providerGroups(trust).map((group) => (
          <li key={group.provider}>
            <ProviderCard {...group} environment={scan.environment} actions={actions} />
          </li>
        ))}
      </ul>
      <BridgeCard scan={scan} />
      <RestartSetup onRestart={onRestartSetup} />
    </div>
  );
}
