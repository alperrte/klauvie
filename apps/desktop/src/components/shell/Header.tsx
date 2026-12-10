import type { ReactNode } from 'react';

import type { ProviderFilter } from '../../api/types';
import { cn } from '../../lib/cn';
import { ProviderMark, Select, type SelectOption } from '../ui';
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
  children?: ReactNode;
}

function providerOptions(totals: Record<ProviderFilter, number>): SelectOption<ProviderFilter>[] {
  return [
    {
      value: 'all',
      label: 'Tüm sağlayıcılar',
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
  return (
    <span className="chip">
      <span className={cn('chip-dot', `chip-dot-${chip.tone}`)} aria-hidden="true" />
      <span className="sr-only">İzleme durumu: </span>
      {chip.label}
    </span>
  );
}

export function Header({ title, chip, provider, compact, children }: HeaderProps) {
  return (
    <header className="top">
      <h1 className="top-title">{title}</h1>
      {children}
      {provider && (
        <Select
          label="Sağlayıcı"
          options={providerOptions(provider.totals)}
          value={provider.value}
          onChange={provider.onChange}
          formatCount={(n) => `${n} oturum`}
          compact={compact}
        />
      )}
      {chip && <HealthChip chip={chip} />}
    </header>
  );
}
