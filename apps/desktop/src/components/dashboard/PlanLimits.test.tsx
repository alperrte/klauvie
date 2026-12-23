import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

import type {
  AccountUsageView,
  ProviderFilter,
  ProviderUsageView,
  UsageView,
} from '../../api/types';
import { setLanguagePreference } from '../../i18n';
import { expectNoAxeViolations } from '../../test/axe';
import { MINUTE, NOW } from '../../test/factories';
import { PlanLimits } from './PlanLimits';

const HOUR = 60 * MINUTE;

function account(overrides: Partial<AccountUsageView> = {}): AccountUsageView {
  const readAt = NOW - 12 * MINUTE;
  return {
    number: 1,
    readAt,
    windows: [
      { periodMinutes: 300, used: 1800, resetsAt: NOW + 84 * MINUTE, readAt },
      { periodMinutes: 10_080, used: 9100, resetsAt: NOW + 50 * HOUR, readAt },
    ],
    ...overrides,
  };
}
const provider = (
  name: 'claude' | 'codex',
  overrides: Partial<ProviderUsageView> = {},
): ProviderUsageView => ({ provider: name, accounts: [], gap: null, ...overrides });

function show(providers: ProviderUsageView[], filter: ProviderFilter = 'all') {
  const usage: UsageView = { revision: '1', notices: true, providers };
  const onIntegrations = vi.fn();
  const result = render(
    <PlanLimits usage={usage} provider={filter} now={NOW} onIntegrations={onIntegrations} />,
  );
  return { ...result, onIntegrations };
}
const rows = () => screen.getAllByRole('listitem').map((row) => row.textContent);

afterEach(() => setLanguagePreference('tr'));

describe('PlanLimits', () => {
  it('shows what is left, when it resets and when it was read', async () => {
    const { container } = show([provider('codex', { accounts: [account()] })]);
    const codex = screen.getByRole('group', { name: 'Codex limitleri' });
    expect(within(codex).getByText('12 dk önce okundu')).toBeInTheDocument();
    expect(rows()).toEqual([
      '5 saatlik1 sa 24 dk sonra yenilenir%82 kaldı',
      'Haftalık2 gün 2 sa sonra yenilenir%9 kaldı',
    ]);
    const [short, week] = screen.getAllByRole('listitem');
    expect(short).toHaveAttribute('data-tone', 'normal');
    expect(week).toHaveAttribute('data-tone', 'critical');
    // One account: no number, it would raise a question instead of answering one.
    expect(screen.queryByText('Hesap 1')).toBeNull();
    await expectNoAxeViolations(container);
  });

  it('never turns a period that ended into "100 % left"', () => {
    const old = account({
      readAt: NOW - 3 * HOUR,
      windows: [{ periodMinutes: 300, used: 9900, resetsAt: NOW - HOUR, readAt: NOW - 3 * HOUR }],
    });
    show([provider('codex', { accounts: [old] })]);
    expect(rows()).toEqual(['5 saatlikDönem bitti, yeni değer bekleniyor']);
    expect(screen.getByText('Son bilinen, 3 sa önce')).toBeInTheDocument();
    expect(document.body.textContent).not.toMatch(/%/);
  });

  it('gives the reason instead of a value, and a way to fix it', async () => {
    const { onIntegrations } = show([provider('claude', { gap: 'notConnected' })]);
    expect(screen.getByText('Klauvie henüz Claude Code limitlerini okumuyor.')).toBeInTheDocument();
    expect(screen.queryByRole('listitem')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Entegrasyonları aç' }));
    expect(onIntegrations).toHaveBeenCalledTimes(1);
  });

  it('keeps old values after a failed reading, named as the last known ones', () => {
    show([provider('codex', { accounts: [account()], gap: 'failed' })]);
    expect(rows()).toHaveLength(2);
    expect(screen.getByText('Son bilinen, 12 dk önce')).toBeInTheDocument();
    expect(screen.getByText(/Son okuma başarısız oldu/)).toBeInTheDocument();
  });

  it('tells accounts apart by number when there are several', () => {
    show([provider('codex', { accounts: [account(), account({ number: 2 })] })]);
    expect(screen.getByText('Hesap 1')).toBeInTheDocument();
    expect(screen.getByText('Hesap 2')).toBeInTheDocument();
  });

  it('hides a provider that is not in use unless the user filters by it', () => {
    const unused = provider('codex', { gap: 'notInstalled' });
    const { unmount, container } = show([provider('claude', { gap: 'notApproved' }), unused]);
    expect(container).toBeEmptyDOMElement();
    unmount();
    show([provider('claude', { accounts: [account()] }), unused], 'codex');
    expect(screen.getByText(/Codex programı bu bilgisayarda bulunamadı/)).toBeInTheDocument();
    expect(screen.queryByRole('group', { name: 'Claude Code limitleri' })).toBeNull();
  });

  it('names the provider the reason is about', () => {
    show([provider('claude', { accounts: [account()], gap: 'noPlan' })]);
    expect(screen.getByText(/^Claude Code şu an plan limiti olmayan/)).toBeInTheDocument();
  });

  it('says when only the terminal can report limits, and where to change it', () => {
    show([provider('claude', { gap: 'waitingTerminal' })]);
    expect(screen.getByText(/yalnızca terminal oturumlarından/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Entegrasyonları aç' })).toBeEnabled();
  });

  it('says the same in English', () => {
    setLanguagePreference('en');
    show([provider('claude', { gap: 'waiting' }), provider('codex', { accounts: [account()] })]);
    expect(screen.getByRole('region', { name: 'Plan limits' })).toBeInTheDocument();
    expect(screen.getByText(/reads them after Claude Code activity/)).toBeInTheDocument();
    expect(rows()[0]).toBe('5-hourResets in 1h 24m82% left');
  });
});
