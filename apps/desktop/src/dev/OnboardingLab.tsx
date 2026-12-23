// Development-only page for the first setup (KL-015B). Reached with `#onboarding`; production
// removes it. The commands are answered here, so no database, hook or running Klauvie is touched.
// `?step=preferences` starts on a step; `?fail=read` or `?fail=change` makes that command fail.
import { mockIPC } from '@tauri-apps/api/mocks';
import { useCallback, useState } from 'react';

import type { OnboardingChange, OnboardingStep, OnboardingView } from '../api/types';
import { Onboarding } from '../components/onboarding/Onboarding';
import { ONBOARDING_STEPS } from '../components/onboarding/useOnboarding';
import { Button } from '../components/ui';

function fakeSetup(params: URLSearchParams) {
  const asked = params.get('step') as OnboardingStep | null;
  const fail = params.get('fail');
  let view: OnboardingView = {
    status: asked ? 'interrupted' : 'notStarted',
    step: asked && ONBOARDING_STEPS.includes(asked) ? asked : 'welcome',
    skipped: [],
    newerAvailable: false,
  };
  const change = (action: OnboardingChange): OnboardingView => {
    if (action.kind === 'start') return { ...view, status: 'inProgress' };
    if (action.kind === 'skipAll') return { ...view, status: 'skipped' };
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
