import type {
  AccountUsageView,
  ProviderFilter,
  ProviderUsageView,
  UsageGap,
  UsageView,
  UsageWindowView,
} from '../../api/types';
import { useI18n } from '../../i18n';
import {
  hasEnded,
  isLastKnown,
  limitTone,
  periodName,
  remaining,
  remainingText,
  resetText,
} from '../../lib/limits';
import { absolute, relative } from '../../lib/time';
import { Button, PROVIDER_NAME, ProviderMark } from '../ui';

/** Reasons the user can do something about on the integrations screen. */
const FIXABLE: ReadonlySet<UsageGap> = new Set(['notConnected', 'notApproved', 'notInstalled']);

function gapKey(usage: ProviderUsageView, gap: UsageGap) {
  if (gap !== 'waiting') return `limits.gap.${gap}` as const;
  return usage.provider === 'claude' ? 'limits.gap.waitingClaude' : 'limits.gap.waitingCodex';
}

/**
 * A provider the user does not use (not approved, not found) and that has nothing to show stays
 * away, unless the user filtered by it.
 */
function shownProviders(usage: UsageView, filter: ProviderFilter): ProviderUsageView[] {
  if (filter !== 'all') return usage.providers.filter((entry) => entry.provider === filter);
  return usage.providers.filter(
    (entry) =>
      entry.accounts.length > 0 || (entry.gap !== 'notApproved' && entry.gap !== 'notInstalled'),
  );
}

function LimitRow({ window, now }: { window: UsageWindowView; now: number }) {
  const i18n = useI18n();
  const { t } = i18n;
  const name = periodName(i18n, window.periodMinutes);
  // The period is over: what was left says nothing about the new one, so no number is shown.
  if (hasEnded(window, now)) {
    return (
      <li className="limit">
        <span className="limit-name">{name}</span>
        <span className="limit-when">{t('limits.ended')}</span>
      </li>
    );
  }
  const reset = resetText(i18n, window, now);
  return (
    <li className="limit" data-tone={limitTone(window.used)}>
      <span className="limit-name">{name}</span>
      {reset !== null && window.resetsAt !== null && (
        <span
          className="limit-when tnum"
          title={t('limits.resetsAt', { date: absolute(i18n, window.resetsAt) })}
        >
          {reset}
        </span>
      )}
      <span className="limit-left tnum">
        {t('limits.left', { percent: remainingText(i18n, window.used) })}
      </span>
      <span className="limit-bar" aria-hidden="true">
        <span style={{ width: `${remaining(window.used) * 100}%` }} />
      </span>
    </li>
  );
}

/** When the values were read; an old reading is named as the last known one. */
function ReadAt({
  usage,
  account,
  now,
}: {
  usage: ProviderUsageView;
  account: AccountUsageView;
  now: number;
}) {
  const i18n = useI18n();
  const old = isLastKnown(usage, account, now);
  return (
    <span className="limits-read tnum" title={absolute(i18n, account.readAt)}>
      {i18n.t(old ? 'limits.lastKnown' : 'limits.readAt', {
        when: relative(i18n, account.readAt, now),
      })}
    </span>
  );
}

export interface PlanLimitsProps {
  usage: UsageView;
  provider: ProviderFilter;
  now: number;
  onIntegrations: () => void;
}

/**
 * What is left of each provider's plan limits (KL-014G.3). Every number is one the provider gave,
 * with the time it was read; without one there is the reason instead. An old reading is named as
 * the last known one, and a period that ended never turns into "100 % left" by itself.
 */
export function PlanLimits({ usage, provider, now, onIntegrations }: PlanLimitsProps) {
  const { t } = useI18n();
  const shown = shownProviders(usage, provider);
  if (shown.length === 0) return null;
  return (
    <section className="limits" aria-label={t('limits.label')}>
      <div className="limits-grid">
        {shown.map((entry) => {
          const title = t('limits.provider', { provider: PROVIDER_NAME[entry.provider] });
          // A single account needs no number, and its reading time fits next to the title.
          const only = entry.accounts.length === 1 ? entry.accounts[0] : undefined;
          return (
            <div key={entry.provider} className="limits-provider" role="group" aria-label={title}>
              <p className="limits-title">
                <ProviderMark provider={entry.provider} size={20} />
                <span className="limits-name">{title}</span>
                {only && <ReadAt usage={entry} account={only} now={now} />}
              </p>
              {entry.accounts.map((account) => (
                <div key={account.number} className="limits-account">
                  {!only && (
                    <p className="limits-title">
                      <span className="limits-number">
                        {t('limits.account', { n: account.number })}
                      </span>
                      <ReadAt usage={entry} account={account} now={now} />
                    </p>
                  )}
                  <ul className="limits-rows">
                    {account.windows.map((window) => (
                      <LimitRow key={window.periodMinutes} window={window} now={now} />
                    ))}
                  </ul>
                </div>
              ))}
              {entry.gap !== null && (
                <p className="limits-gap">
                  {t(gapKey(entry, entry.gap))}
                  {FIXABLE.has(entry.gap) && (
                    <Button size="sm" variant="ghost" onClick={onIntegrations}>
                      {t('limits.openIntegrations')}
                    </Button>
                  )}
                </p>
              )}
            </div>
          );
        })}
      </div>
    </section>
  );
}
