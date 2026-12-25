// Test-only stand-in for the Tauri backend. It is injected into the page before the production
// bundle runs, so the bundle under test is the one that ships. Never imported by src/.
import type { Page } from '@playwright/test';

import type {
  CenterItem,
  DashboardView,
  EnvironmentView,
  OnboardingView,
  PopupView,
  TrustView,
  UpdateView,
  UsageView,
} from '../src/api/types';

export interface MockSetup {
  dashboard: DashboardView;
  trust: TrustView;
  /** The stored notification history behind the Notifications screen (KL-011). */
  history?: CenterItem[];
  /** What the popup window is showing (KL-012); null or absent: no popup. */
  popup?: PopupView | null;
  /** Stored plan limits (KL-014G.3); absent: none read and nothing connected. */
  usage?: UsageView;
  /** The stored first setup (KL-015); absent: it cannot be read, so the Dashboard opens. */
  onboarding?: OnboardingView;
  /** What the scan for tools finds (KL-015). */
  environment?: EnvironmentView;
  /** What GitHub has, for a copy that can install it; absent: nothing published, built from source. */
  update?: UpdateView;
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
    (window as Json).__setDashboard = (next: Json) => {
      state.dashboard = next;
    };
    const all = Object.values(state.dashboard.sections as Json).flatMap((s: Json) => s.sessions);
    const bump = () => {
      state.dashboard.revision = String(BigInt(state.dashboard.revision) + 1n);
    };
    // The stored history behind the notification centre. Like the real service, a change here
    // bumps the revision and moves the dashboard's counters and desk notes; sessions never change.
    const history: Json[] = state.history ?? [];
    const kindOf = (n: Json) =>
      n.kind.kind === 'readyToReview'
        ? 'readyToReview'
        : n.kind.attention === 'other'
          ? 'otherAttention'
          : n.kind.attention;
    const order = (a: Json, b: Json) =>
      b.notification.createdAt - a.notification.createdAt ||
      Number(BigInt(b.notification.receipt) - BigInt(a.notification.receipt));
    const stateOf = (n: Json) => (n.dismissedAt ? 'dismissed' : n.readAt ? 'read' : 'unread');
    const matches = (item: Json, f: Json, ignoreStatus = false) => {
      const n = item.notification;
      const needle = f.search?.toLowerCase();
      return (
        (ignoreStatus ||
          f.status === 'all' ||
          stateOf(n) === f.status ||
          (f.status === 'earlier' && stateOf(n) !== 'unread')) &&
        (f.provider === 'all' || n.provider === f.provider) &&
        (f.project === null || item.projectName === f.project) &&
        (f.kind === null || kindOf(n) === f.kind) &&
        (f.since === null || n.createdAt >= f.since) &&
        (f.until === null || n.createdAt < f.until) &&
        (!needle || (item.projectName ?? '').toLowerCase().includes(needle))
      );
    };
    const tally = (list: Json[]) => ({
      unread: list.filter((i) => stateOf(i.notification) === 'unread').length,
      read: list.filter((i) => stateOf(i.notification) === 'read').length,
      dismissed: list.filter((i) => stateOf(i.notification) === 'dismissed').length,
    });
    const syncDashboard = () => {
      const rows = new Map<string, Json>();
      for (const { notification: n } of history) {
        const key = [n.provider, JSON.stringify(n.kind), n.priority, !!n.readAt, !!n.dismissedAt];
        const row = rows.get(key.join('|')) ?? {
          provider: n.provider,
          kind: n.kind,
          priority: n.priority,
          read: !!n.readAt,
          dismissed: !!n.dismissedAt,
          count: 0,
        };
        row.count += 1;
        rows.set(key.join('|'), row);
      }
      state.dashboard.notificationCounts = [...rows.values()];
      const alive = new Map(history.map((i) => [i.notification.receipt, i.notification]));
      state.dashboard.notifications = state.dashboard.notifications
        .filter((n: Json) => alive.has(n.receipt))
        .map((n: Json) => ({ ...n, ...alive.get(n.receipt) }));
    };
    if (history.length) syncDashboard();
    const mine = (sessionId: string) =>
      state.dashboard.notifications.filter((n: Json) => n.sessionId === sessionId);
    const find = (receipt: string) =>
      state.dashboard.notifications.find((n: Json) => n.receipt === receipt);

    const callbacks = new Map<number, (event: Json) => void>();
    const listeners: Record<string, number[]> = {};
    let nextCallback = 1;
    (window as Json).__emit = (event: string, payload: unknown) => {
      for (const id of listeners[event] ?? []) callbacks.get(id)?.({ event, id, payload });
    };

    // The setup survives a reload, as the stored one survives a restart.
    const SETUP = 'e2e.onboarding';
    const STEPS = [
      'welcome',
      'preferences',
      'providers',
      'connections',
      'providerApproval',
      'verification',
      'celebration',
    ];
    const ENDED: Record<string, string> = { skipAll: 'skipped', complete: 'completed' };
    const setup = () => {
      if (!state.onboarding) throw { kind: 'internal' };
      const stored = sessionStorage.getItem(SETUP);
      return stored ? JSON.parse(stored) : state.onboarding;
    };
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
      open_session: () => null,
      panel_trust: () => state.trust,
      check_panel_trust: ({ configuration }) => {
        for (const c of state.trust.candidates) {
          if (c.configurationId === configuration.configurationId) {
            c.health = 'verified';
            c.liveVerified = true;
            c.status = c.trusted ? 'connected' : 'approvalNeeded';
          }
        }
        return state.trust;
      },
      approve_panel_trust: ({ approval }) => {
        const c = state.trust.candidates.find(
          (x: Json) => x.configurationId === approval.configurationId,
        );
        c.trusted = true;
        c.status = 'connected';
        state.trust.records.push({
          provider: approval.provider,
          configurationId: approval.configurationId,
          scope: c.scope,
          surface: approval.surface,
          directory: c.directory,
          approvedAt: Date.now(),
          contractVersion: state.trust.contractVersion,
          validity: 'valid',
          status: 'connected',
          selected: approval.capabilities,
          active: approval.capabilities,
          withdrawn: [],
        });
        return state.trust;
      },
      plan_provider_setup: ({ configuration, kind }) => {
        const removed = kind === 'removeHooks' ? ['Stop', 'SessionEnd'] : [];
        state.plan = { kind, ...configuration };
        return {
          planId: 1,
          kind,
          provider: configuration.provider,
          file: 'C:\\Users\\dev\\settings.json',
          added: kind === 'repairHooks' ? ['SubagentStart', 'SubagentStop'] : [],
          updated: [],
          removed,
          keepsBackup: true,
          providerReviewRequired: kind === 'repairHooks' && configuration.provider === 'codex',
          keepsOwnStatusLine: false,
        };
      },
      apply_provider_setup: () => {
        const { kind, configurationId } = state.plan;
        const same = (item: Json) => item.configurationId === configurationId;
        const removal = kind === 'removeHooks';
        for (const found of (state.environment?.configurations ?? []).filter(same)) {
          found.hooks = removal ? 'absent' : 'installed';
        }
        for (const c of state.trust.candidates.filter(same)) {
          c.health = removal ? 'disconnected' : 'configured';
          c.status = removal ? 'notInstalled' : 'waitingForActivity';
          if (removal) c.trusted = false;
        }
        if (removal) state.trust.records = state.trust.records.filter((r: Json) => !same(r));
        return state.trust;
      },
      revoke_panel_trust: ({ configuration }) => {
        state.trust.records = state.trust.records.filter(
          (r: Json) => r.configurationId !== configuration.configurationId,
        );
        for (const c of state.trust.candidates) {
          if (c.configurationId === configuration.configurationId) {
            c.trusted = false;
            c.status = 'approvalNeeded';
          }
        }
        return state.trust;
      },
      notification_center: ({ query }) => {
        const found = history.filter((i) => matches(i, query.filter)).sort(order);
        const shown = found.slice(0, query.limit);
        const names = new Map<string, number>();
        for (const i of history) {
          if (i.projectName) names.set(i.projectName, (names.get(i.projectName) ?? 0) + 1);
        }
        const newest = history.reduce(
          (max, i) => (BigInt(i.notification.receipt) > max ? BigInt(i.notification.receipt) : max),
          0n,
        );
        return {
          revision: state.dashboard.revision,
          items: shown,
          total: found.length,
          more: found.length > shown.length,
          canGrow: query.limit < 500,
          through: history.length ? String(newest) : null,
          counts: tally(history.filter((i) => matches(i, query.filter, true))),
          totals: tally(history),
          projects: [...names]
            .map(([name, count]) => ({ name, count }))
            .sort((a, b) => a.name.localeCompare(b.name)),
        };
      },
      change_notifications: ({ change }) => {
        const target =
          change.target.kind === 'receipts'
            ? history.filter((i) => change.target.receipts.includes(i.notification.receipt))
            : history.filter(
                (i) =>
                  BigInt(i.notification.receipt) <= BigInt(change.target.through) &&
                  matches(i, change.target.filter),
              );
        let affected = 0;
        for (const item of target) {
          const n = item.notification;
          if (change.action === 'delete') {
            history.splice(history.indexOf(item), 1);
            affected += 1;
          } else if (change.action === 'markRead' && !n.readAt && !n.dismissedAt) {
            n.readAt = Date.now();
            affected += 1;
          } else if (change.action === 'markUnread' && n.readAt && !n.dismissedAt) {
            n.readAt = null;
            affected += 1;
          } else if (change.action === 'dismiss' && !n.dismissedAt) {
            n.dismissedAt = Date.now();
            affected += 1;
          }
        }
        if (affected) {
          syncDashboard();
          bump();
        }
        return { affected, complete: true };
      },
      show_more_sessions: () => state.dashboard,
      show_more_notifications: ({ session }) => handlers.session_notifications!({ session }),
      // Session care (KL-014G.2): renaming, hiding and forgetting change the dashboard like the
      // real service does, and bump the revision.
      rename_session: ({ session, name }) => {
        const found = all.find((s: Json) => s.sessionId === session.sessionId);
        if (!found) return { changed: false };
        found.name = typeof name === 'string' && name.trim() ? name.trim() : null;
        bump();
        return { changed: true };
      },
      hide_session: ({ session }) => {
        let changed = false;
        for (const section of Object.values(state.dashboard.sections) as Json[]) {
          const before = section.sessions.length;
          section.sessions = section.sessions.filter(
            (s: Json) => s.sessionId !== session.sessionId,
          );
          section.total = section.sessions.length;
          changed ||= before !== section.sessions.length;
        }
        if (changed) bump();
        return { changed };
      },
      forget_sessions: () => ({ affected: 0, complete: true }),
      retention: () => state.retention ?? 'seven',
      set_retention: ({ retention }) => {
        state.retention = retention;
        return null;
      },
      usage_limits: () => state.usage ?? { revision: '1', notices: true, providers: [] },
      set_usage_notices: ({ enabled }) => {
        state.usage = {
          ...(state.usage ?? { revision: '1', providers: [] }),
          notices: enabled,
        };
        return null;
      },
      set_claude_limits: ({ enabled }) => {
        state.trust.claudeLimits = enabled ? 'on' : 'off';
        return state.trust;
      },
      onboarding: () => setup(),
      // Like Rust: a change counts only from the step that is stored.
      change_onboarding: ({ change }) => {
        const view = setup();
        if ('from' in change && change.from !== view.step) throw { kind: 'onboardingMoved' };
        if (change.kind === 'complete' && view.step !== 'celebration') {
          throw { kind: 'onboardingMoved' };
        }
        const next = { ...view, status: ENDED[change.kind] ?? 'inProgress' };
        if ('from' in change) next.step = STEPS[STEPS.indexOf(view.step) + 1];
        if (change.kind === 'restart') Object.assign(next, { step: STEPS[0], skipped: [] });
        if (change.kind === 'skipStep') next.skipped = [...view.skipped, change.from];
        sessionStorage.setItem(SETUP, JSON.stringify(next));
        return next;
      },
      environment: () => state.environment,
      app_info: () => ({
        version: '0.1.0',
        channel: 'development',
        updates: state.update ? 'available' : 'development',
        license: 'License text',
      }),
      update_install: () => ({ kind: 'idle' }),
      cancel_update: () => null,
      download_update: () => null,
      install_update: () => null,
      check_for_updates: () => state.update ?? { kind: 'noReleases' },
      open_project_page: () => null,
      third_party_notices: () => 'Notices text',
      install_bridge: ({ editors }) => {
        for (const target of state.environment.bridgeTargets) {
          if (editors.includes(target.editor)) target.state = 'current';
        }
        state.environment.bridge = 'current';
        return null;
      },
      bridge_connected: () => false,
      retry_runtime: () => null,
      set_tray_language: () => null,
      popup_current: () => state.popup ?? null,
      popup_open: () => null,
      popup_go: () => null,
      popup_close: () => null,
      popup_hold: () => null,
      popup_settled: () => null,
      // Events: `listen` registers the callback `transformCallback` returned an id for;
      // `window.__emit(event, payload)` plays the backend sending one.
      'plugin:event|listen': ({ event, handler }) => {
        (listeners[event] ??= []).push(handler);
        return handler;
      },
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
      transformCallback: (callback: (event: Json) => void) => {
        const id = nextCallback++;
        callbacks.set(id, callback);
        return id;
      },
      unregisterCallback: (id: number) => {
        callbacks.delete(id);
      },
      convertFileSrc: (path: string) => path,
    };
  }, setup);
}

/** Plays the backend sending an event to the page (the popup window or the main window). */
export function emitEvent(page: Page, event: string, payload: unknown): Promise<void> {
  return page.evaluate(
    ([name, data]) =>
      (window as unknown as { __emit: (e: string, p: unknown) => void }).__emit(
        name as string,
        data,
      ),
    [event, payload] as const,
  );
}

/** Changes what the backend has stored; the page learns of it from an event, as in the real app. */
export function replaceDashboard(page: Page, next: DashboardView): Promise<void> {
  return page.evaluate(
    (view) =>
      (window as unknown as { __setDashboard: (v: DashboardView) => void }).__setDashboard(view),
    next,
  );
}

export function callsOf(page: Page): Promise<Call[]> {
  return page.evaluate(() => (window as unknown as { __calls: Call[] }).__calls);
}

export async function commandsOf(page: Page): Promise<string[]> {
  return (await callsOf(page)).map((call) => call.cmd);
}
