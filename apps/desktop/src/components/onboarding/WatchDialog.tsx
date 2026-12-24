import { useRef } from 'react';

import type { ProviderId } from '../../api/types';
import { useI18n } from '../../i18n';
import { capabilityLabel } from '../integrations/capabilities';
import type { ProviderGroup } from '../integrations/connection';
import { Button, Modal, PROVIDER_NAME, ProviderMark } from '../ui';

interface WatchDialogProps {
  providers: readonly ProviderId[];
  groups: readonly ProviderGroup[];
  onClose: () => void;
}

/** What Klauvie can watch per chosen tool, as the contract allows it, and what it cannot. */
export function WatchDialog({ providers, groups, onClose }: WatchDialogProps) {
  const { t } = useI18n();
  const close = useRef<HTMLButtonElement>(null);
  return (
    <Modal
      role="dialog"
      title={t('onboarding.watch.title')}
      initialFocus={close}
      onCancel={onClose}
    >
      <div className="modal-body onb-watch">
        <p>{t('onboarding.watch.where')}</p>
        <div className="onb-watch-tools">
          {providers.map((provider) => {
            const group = groups.find((item) => item.provider === provider);
            const events = (group?.main?.candidate?.capabilities ?? []).filter(
              (option) => option.vsCodePanel,
            );
            return (
              <section key={provider}>
                <h3>
                  <ProviderMark provider={provider} />
                  {PROVIDER_NAME[provider]}
                </h3>
                {events.length > 0 ? (
                  <ul>
                    {events.map(({ capability }) => (
                      <li key={capability}>{capabilityLabel(t, capability)}</li>
                    ))}
                  </ul>
                ) : (
                  <p>{t('onboarding.watch.unknown')}</p>
                )}
                <p>{t(`onboarding.watch.limits.${provider}`)}</p>
                {provider === 'codex' ? <p>{t('onboarding.watch.gaps.codex')}</p> : null}
              </section>
            );
          })}
        </div>
      </div>
      <div className="modal-actions">
        <Button ref={close} onClick={onClose}>
          {t('common.close')}
        </Button>
      </div>
    </Modal>
  );
}
