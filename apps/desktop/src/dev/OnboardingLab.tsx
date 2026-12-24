// Development-only page for the first setup (KL-015B). Reached with `#onboarding`; production
// removes it. The commands are answered here, so no database, hook or running Klauvie is touched.
// `?step=preferences` starts on a step; `?fail=read`, `change`, `environment` or `trust` makes that
// command fail. `?env=` picks what is installed (ENVIRONMENTS); its default is a new computer with
// both. `?trust=connected,waitingForActivity` sets the connection states of Claude Code and Codex;
// `?live=claude,codex` names the connections a real event has verified.
import { mockIPC } from '@tauri-apps/api/mocks';
import { useCallback, useState } from 'react';

import type {
  ConnectionStatus,
  EnvironmentView,
  HookPresence,
  OnboardingChange,
  OnboardingStep,
  OnboardingView,
  ProviderId,
  TrustCandidateView,
  TrustView,
} from '../api/types';
import { Onboarding } from '../components/onboarding/Onboarding';
import { ONBOARDING_STEPS } from '../components/onboarding/useOnboarding';
import { Button } from '../components/ui';

const BOTH: EnvironmentView = {
  claudeCode: 'found',
  claudeCodeExtension: 'found',
  codex: 'found',
  codexExtension: 'notFound',
  vsCode: 'found',
  bridge: 'missing',
  configurations: [
    { provider: 'claude', configurationId: 'c', scope: 'user', hooks: 'absent' },
    { provider: 'codex', configurationId: 'x', scope: 'user', hooks: 'absent' },
  ],
  unreadable: [],
};
const NO_CLAUDE = { claudeCode: 'notFound', claudeCodeExtension: 'notFound' } as const;
const NO_CODEX = { codex: 'notFound', codexExtension: 'notFound' } as const;

function withHooks(claude: HookPresence, codex: HookPresence): Partial<EnvironmentView> {
  const [first, second] = BOTH.configurations;
  return {
    configurations: [
      { ...first!, hooks: claude },
      { ...second!, hooks: codex },
    ],
  };
}

const ENVIRONMENTS: Record<string, Partial<EnvironmentView>> = {
  both: {},
  claude: NO_CODEX,
  codex: NO_CLAUDE,
  none: { ...NO_CLAUDE, ...NO_CODEX, vsCode: 'notFound', configurations: [] },
  unsure: {
    claudeCode: 'undetermined',
    claudeCodeExtension: 'undetermined',
    codex: 'undetermined',
    codexExtension: 'undetermined',
    vsCode: 'undetermined',
    bridge: 'undetermined',
    configurations: [],
    unreadable: ['claude', 'codex'],
  },
  ready: { ...withHooks('installed', 'installed'), bridge: 'current' },
  mixed: { ...withHooks('installed', 'broken'), bridge: 'outdated' },
};

function trustOf([claude, codex]: string[], live: string[]): TrustView {
  const candidate = (provider: ProviderId, status = 'notInstalled'): TrustCandidateView => ({
    provider,
    configurationId: provider,
    scope: 'user',
    directory: '',
    status: status as ConnectionStatus,
    liveVerified: live.includes(provider),
    health: 'notChecked',
    providerReviewMayBeRequired: provider === 'codex',
    receiverAuthenticated: false,
    timeLimitOutdated: false,
    capabilities: [],
    trusted: status === 'connected',
    statusLine: null,
  });
  return {
    contractVersion: 1,
    records: [],
    candidates: [candidate('claude', claude), candidate('codex', codex)],
    unreadable: [],
    loadFailed: false,
    claudeLimits: false,
  };
}

function fakeSetup(params: URLSearchParams) {
  const asked = params.get('step') as OnboardingStep | null;
  const fail = params.get('fail');
  let view: OnboardingView = {
    status: asked ? 'interrupted' : 'notStarted',
    step: asked && ONBOARDING_STEPS.includes(asked) ? asked : 'welcome',
    skipped: [],
    newerAvailable: false,
  };
  const environment = { ...BOTH, ...ENVIRONMENTS[params.get('env') ?? 'both'] };
  const change = (action: OnboardingChange): OnboardingView => {
    if (action.kind === 'start') return { ...view, status: 'inProgress' };
    if (action.kind === 'skipAll') return { ...view, status: 'skipped' };
    if (action.kind === 'complete') return { ...view, status: 'completed' };
    if (!('from' in action) || action.from !== view.step) throw { kind: 'onboardingMoved' };
    return {
      ...view,
      step: ONBOARDING_STEPS[ONBOARDING_STEPS.indexOf(view.step) + 1]!,
      skipped: action.kind === 'skipStep' ? [...view.skipped, view.step] : view.skipped,
    };
  };
  mockIPC((command, args) => {
    if (command === 'onboarding' && fail !== 'read') return view;
    if (command === 'change_onboarding' && fail !== 'change') {
      view = change((args as { change: OnboardingChange }).change);
      return view;
    }
    if (command === 'environment') {
      if (fail === 'environment') throw { kind: 'timeout' };
      return environment;
    }
    if ((command === 'panel_trust' || command === 'check_panel_trust') && fail !== 'trust') {
      return trustOf(params.get('trust')?.split(',') ?? [], params.get('live')?.split(',') ?? []);
    }
    throw { kind: 'storage' };
  });
  return () => `${view.status}, ${view.step}`;
}

export default function OnboardingLab() {
  const [stored] = useState(() => fakeSetup(new URLSearchParams(window.location.search)));
  const [closedAt, setClosedAt] = useState<string | null>(null);
  const onClose = useCallback(() => setClosedAt(stored()), [stored]);
  if (closedAt === null) return <Onboarding onClose={onClose} />;
  return (
    <main className="grid h-screen place-content-center justify-items-center gap-4">
      <p>Setup closed ({closedAt}).</p>
      <Button onClick={() => window.location.reload()}>Reload</Button>
    </main>
  );
}
