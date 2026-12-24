import type { ReactNode } from 'react';

import type { Capability } from '../../api/types';
import { useI18n, type I18n } from '../../i18n';
import { absolute } from '../../lib/time';
import { surfaceLabel } from '../dashboard/actions';
import { capabilityLabel } from './capabilities';
import type { Entry } from './connection';
import { More } from './More';
import { HEALTH_KEY, SCOPE_KEY } from './status';

/** The surface the user declared, or the ones the contract allows any event on. */
function supportedSurfaces(i18n: I18n, { record, state, candidate }: Entry): string {
  if (record?.surface && state === 'connected')
    return i18n.t('integrations.declared', { surface: surfaceLabel(i18n, record.surface) });
  const surfaces = (['vsCodePanel', 'cli'] as const).filter((surface) =>
    candidate?.capabilities.some((option) => option[surface]),
  );
  return surfaces.map((surface) => surfaceLabel(i18n, surface)).join(', ') || i18n.t('common.none');
}

function Detail({ label, mono = false, children }: DetailProps) {
  return (
    <div>
      <dt>{label}</dt>
      <dd className={mono ? 'mono-text' : 'tnum'}>{children}</dd>
    </div>
  );
}

interface DetailProps {
  label: string;
  mono?: boolean;
  children: ReactNode;
}

/** Paths, ids, check details, contract and approval dates: kept out of the main view. */
export function EntryDetails({ entry, children }: { entry: Entry; children?: ReactNode }) {
  const i18n = useI18n();
  const { t } = i18n;
  const { candidate, record } = entry;
  const events = (capabilities: readonly Capability[]) =>
    capabilities.map((capability) => capabilityLabel(t, capability)).join(', ') || t('common.none');
  const allowed = (candidate?.capabilities ?? [])
    .filter((option) => option.vsCodePanel || option.cli)
    .map((option) => option.capability);
  return (
    <More summary={t('integrations.advanced')}>
      <dl className="tech-list intg-tech">
        <Detail label={t('integrations.detail.directory')} mono>
          {entry.directory}
        </Detail>
        {entry.scope && (
          <Detail label={t('integrations.detail.scope')}>{t(SCOPE_KEY[entry.scope])}</Detail>
        )}
        <Detail label={t('integrations.detail.id')} mono>
          {entry.configurationId.slice(0, 12)}
        </Detail>
        <Detail label={t('integrations.detail.check')}>
          {candidate
            ? `${t(`${HEALTH_KEY[candidate.health]}.label`)} ${t(`${HEALTH_KEY[candidate.health]}.hint`)}`
            : t('integrations.detail.notFound')}
        </Detail>
        {candidate && !candidate.liveVerified && entry.state === 'connected' && (
          <Detail label={t('integrations.detail.firstEvent')}>
            {t('integrations.detail.firstEventBody')}
          </Detail>
        )}
        <Detail label={t('integrations.facts.surface')}>{supportedSurfaces(i18n, entry)}</Detail>
        {candidate && <Detail label={t('integrations.facts.allowed')}>{events(allowed)}</Detail>}
        {record && (
          <>
            <Detail label={t('integrations.detail.approval')}>
              {t('integrations.detail.approvedAt', {
                when: absolute(i18n, record.approvedAt),
                version: record.contractVersion,
              })}
            </Detail>
            <Detail label={t('integrations.detail.selected')}>{events(record.selected)}</Detail>
            {record.withdrawn.length > 0 && (
              <Detail label={t('integrations.detail.withdrawn')}>
                {t('integrations.detail.withdrawnBody', { events: events(record.withdrawn) })}
              </Detail>
            )}
          </>
        )}
      </dl>
      {children}
    </More>
  );
}
