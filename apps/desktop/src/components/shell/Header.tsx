import type { ReactNode } from 'react';
import { ArrowLeft } from 'lucide-react';

import type { ProviderFilter } from '../../api/types';
import { useI18n, type Translate } from '../../i18n';
import { cn } from '../../lib/cn';
import { IconButton, ProviderMark, Select, type SelectOption } from '../ui';
import type { Chip } from './health';

export interface ProviderPicker {
  value: ProviderFilter;
  totals: Record<ProviderFilter, number>;
  onChange: (provider: ProviderFilter) => void;
}

export interface HeaderProps {
  title: string;
  chip: Chip | null;
  /** Hidden while starting (§10.1) and on screens without a provider filter. */
  provider?: ProviderPicker | undefined;
  compact: boolean;
  /** The notification bell; only on the Sessions screen. */
  bell?: ReactNode;
  /** Shown on screens reached from elsewhere (Settings): returns to the previous screen. */
  onBack?: (() => void) | undefined;
  children?: ReactNode;
}

function providerOptions(
  t: Translate,
  totals: Record<ProviderFilter, number>,
): SelectOption<ProviderFilter>[] {
  return [
    {
      value: 'all',
      label: t('header.allProviders'),
      count: totals.all,
      separatorAfter: true,
      leading: (
        <span className="inline-flex gap-[3px]">
          <ProviderMark provider="claude" size={20} />
          <ProviderMark provider="codex" size={20} />
        </span>
      ),
    },
    {
      value: 'claude',
      label: 'Claude Code',
      count: totals.claude,
      leading: <ProviderMark provider="claude" size={20} />,
    },
    {
      value: 'codex',
      label: 'Codex',
      count: totals.codex,
      leading: <ProviderMark provider="codex" size={20} />,
    },
  ];
}

/** Monitoring chip (§9.1). Information only, not a button; colour is never its only carrier. */
export function HealthChip({ chip }: { chip: Chip }) {
  const { t } = useI18n();
  return (
    <span className="chip">
      <span className={cn('chip-dot', `chip-dot-${chip.tone}`)} aria-hidden="true" />
      <span className="sr-only">{t('header.monitoring')}</span>
      {chip.label}
    </span>
  );
}

export function Header({ title, chip, provider, compact, bell, onBack, children }: HeaderProps) {
  const { t } = useI18n();
  return (
    <header className="top">
      {onBack && <IconButton icon={ArrowLeft} label={t('settings.back')} onClick={onBack} />}
      <h1 className="top-title">{title}</h1>
      {children}
      {bell}
      {provider && (
        <Select
          label={t('header.provider')}
          options={providerOptions(t, provider.totals)}
          value={provider.value}
          onChange={provider.onChange}
          formatCount={(n) => t('count.sessions', { count: n })}
          compact={compact}
        />
      )}
      {chip && <HealthChip chip={chip} />}
    </header>
  );
}
