// Test-only stand-in for the Tauri backend. It is injected into the page before the production
// bundle runs, so the bundle under test is the one that ships. Never imported by src/.
import type { Page } from '@playwright/test';

import type { DashboardView, TrustView } from '../src/api/types';

export interface MockSetup {
  dashboard: DashboardView;
  trust: TrustView;
  /** Commands that reject, with the typed error the backend would send. */
  failures?: Record<string, unknown>;
}

export interface Call {
  cmd: string;
  args: unknown;
}

export async function installBackend(page: Page, setup: MockSetup): Promise<void> {
  await page.addInitScript((initial: MockSetup) => {
    // The browser side is untyped on purpose: it mirrors JSON the real backend sends.
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    type Json = any;
    const state: Json = structuredClone(initial);
    const calls: Call[] = [];
    (window as Json).__calls = calls;
    const all = Object.values(state.dashboard.sections as Json).flatMap((s: Json) => s.sessions);
    const bump = () => {
      state.dashboard.revision = String(BigInt(state.dashboard.revision) + 1n);
    };
    const mine = (sessionId: string) =>
      state.dashboard.notifications.filter((n: Json) => n.sessionId === sessionId);
    const find = (receipt: string) =>
      state.dashboard.notifications.find((n: Json) => n.receipt === receipt);

    const handlers: Record<string, (args: Json) => unknown> = {
      dashboard: () => state.dashboard,
      health: () => state.dashboard.health,
      select_provider: ({ provider }) => {
        const view = structuredClone(state.dashboard);
        view.provider = provider;
        for (const section of Object.values(view.sections) as Json[]) {
          section.sessions = section.sessions.filter(
            (s: Json) => provider === 'all' || s.provider === provider,
          );
          section.total = section.sessions.length;
        }
        view.notifications = view.notifications.filter(
          (n: Json) => provider === 'all' || n.provider === provider,
        );
        return view;
      },
      session_notifications: ({ session }) => {
        const found = all.find((s: Json) => s.sessionId === session.sessionId);
        const list = mine(session.sessionId);
        const active = list.filter((n: Json) => !n.dismissedAt);
        const dismissed = list.filter((n: Json) => n.dismissedAt);
        return {
          revision: state.dashboard.revision,
          provider: session.provider,
          sessionId: session.sessionId,
          session: found,
          active,
          activeTotal: active.length,
          moreActive: false,
          dismissed,
          dismissedTotal: dismissed.length,
          moreDismissed: false,
        };
      },
      mark_read: ({ receipt }) => {
        const item = find(receipt);
        if (item) item.readAt = Date.now();
        bump();
        return { changed: true };
      },
      dismiss: ({ receipt }) => {
        const item = find(receipt);
        if (item) item.dismissedAt = Date.now();
        bump();
        return { changed: true };
      },
      acknowledge_pending_summary: () => {
        state.dashboard.pendingSummary = null;
        return null;
      },
      open_workspace_folder: () => null,
      panel_trust: () => state.trust,
      check_panel_trust: ({ configuration }) => {
        for (const c of state.trust.candidates) {
          if (c.configurationId === configuration.configurationId) c.health = 'verified';
        }
        return state.trust;
      },
      approve_panel_trust: ({ approval }) => {
        const c = state.trust.candidates.find(
          (x: Json) => x.configurationId === approval.configurationId,
        );
        c.trusted = true;
        state.trust.records.push({
          provider: approval.provider,
          configurationId: approval.configurationId,
          scope: c.scope,
          surface: approval.surface,
          directory: c.directory,
          approvedAt: Date.now(),
          contractVersion: state.trust.contractVersion,
          validity: 'valid',
          selected: approval.capabilities,
          active: approval.capabilities,
          withdrawn: [],
        });
        return state.trust;
      },
      revoke_panel_trust: ({ configuration }) => {
        state.trust.records = state.trust.records.filter(
          (r: Json) => r.configurationId !== configuration.configurationId,
        );
        for (const c of state.trust.candidates) {
          if (c.configurationId === configuration.configurationId) c.trusted = false;
        }
        return state.trust;
      },
      set_tray_language: () => null,
      'plugin:event|listen': () => 1,
      'plugin:event|unlisten': () => null,
    };

    (window as Json).__TAURI_INTERNALS__ = {
      invoke: async (cmd: string, args: Json) => {
        if (!cmd.startsWith('plugin:')) calls.push({ cmd, args });
        if (state.failures?.[cmd]) throw state.failures[cmd];
        const handler = handlers[cmd];
        if (!handler) throw { kind: 'internal' };
        return structuredClone(handler(args));
      },
      transformCallback: () => 1,
      unregisterCallback: () => {},
      convertFileSrc: (path: string) => path,
    };
  }, setup);
}

export function callsOf(page: Page): Promise<Call[]> {
  return page.evaluate(() => (window as unknown as { __calls: Call[] }).__calls);
}

export async function commandsOf(page: Page): Promise<string[]> {
  return (await callsOf(page)).map((call) => call.cmd);
}
