import type { ReactNode } from 'react';
import { Languages } from 'lucide-react';

import type { ProviderFilter } from '../../api/types';
import {
  LANGUAGE_PREFERENCES,
  setLanguagePreference,
  useI18n,
  useLanguagePreference,
  type LanguagePreference,
  type Translate,
} from '../../i18n';
import { cn } from '../../lib/cn';
import { Icon, ProviderMark, Select, type SelectOption } from '../ui';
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

/**
 * Compact language picker. The settings screen is not built yet; when it is, this moves there.
 * Language names are written in their own language so they stay readable after a wrong pick.
 */
export function LanguageSelect({ compact }: { compact: boolean }) {
  const { t } = useI18n();
  const preference = useLanguagePreference();
  const names: Record<LanguagePreference, string> = {
    en: 'English',
    tr: 'Türkçe',
    system: t('language.system'),
  };
  const options = LANGUAGE_PREFERENCES.map((value): SelectOption<LanguagePreference> => ({
    value,
    label: names[value],
    leading: <Icon icon={Languages} size={18} className="text-ink-muted" />,
  }));
  return (
    <Select
      label={t('language.label')}
      options={options}
      value={preference}
      onChange={setLanguagePreference}
      compact={compact}
    />
  );
}

export function Header({ title, chip, provider, compact, bell, children }: HeaderProps) {
  const { t } = useI18n();
  return (
    <header className="top">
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
      <LanguageSelect compact={compact} />
      {chip && <HealthChip chip={chip} />}
    </header>
  );
}
