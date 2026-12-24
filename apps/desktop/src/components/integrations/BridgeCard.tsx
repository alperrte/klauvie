import { useId } from 'react';
import { Puzzle } from 'lucide-react';

import { errorMessage } from '../../api/client';
import { useI18n } from '../../i18n';
import { Button, Icon } from '../ui';
import { BridgeDialog } from './BridgeDialog';
import { More } from './More';
import { bridgeState, isOutdated, useBridgeSetup } from './useBridgeSetup';
import type { EnvironmentScan } from './useEnvironment';

/** The optional VS Code extension behind "Go to session": whether it is there and answers. */
export function BridgeCard({
  scan: { environment, error, scanning, scan },
}: {
  scan: EnvironmentScan;
}) {
  const i18n = useI18n();
  const { t } = i18n;
  const titleId = useId();
  const setup = useBridgeSetup(environment, scan);
  const { targets, ask } = setup;
  const shown = environment && bridgeState(environment.bridge, setup);
  const failure = setup.error ?? error;
  return (
    <section className="intg-card" aria-labelledby={titleId} aria-busy={scanning || undefined}>
      <header className="intg-head">
        <Icon icon={Puzzle} size={22} />
        <div className="intg-who">
          <h2 id={titleId} className="intg-title">
            Klauvie Bridge
          </h2>
          <p className="intg-sub">{t('bridge.optional')}</p>
        </div>
      </header>
      {(shown || !failure) && (
        <p className="intg-status">{t(shown ? `bridge.state.${shown}` : 'bridge.looking')}</p>
      )}
      {failure && (
        <p className="intg-failed" role="alert">
          {errorMessage(i18n, failure)}
        </p>
      )}
      {(shown === 'waiting' || shown === 'updated') && (
        <More summary={t('bridge.reloadHow')}>
          <p className="intg-hint">{t('bridge.reloadDetail')}</p>
        </More>
      )}
      <div className="intg-acts">
        {targets.length > 0 && (
          <Button size="sm" onClick={ask}>
            {t(targets.some(isOutdated) ? 'bridge.update' : 'bridge.add')}
          </Button>
        )}
        <Button size="sm" variant="ghost" disabled={scanning} onClick={scan}>
          {t('bridge.lookAgain')}
        </Button>
      </div>
      <BridgeDialog setup={setup} />
    </section>
  );
}
