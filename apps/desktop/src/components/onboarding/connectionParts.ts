// Sorts what the scan found into what is in place and what is still missing. It says nothing about
// a working connection: only Rust can, once a real event has arrived.
import type { BridgePresence, EnvironmentView, HookPresence, ProviderId } from '../../api/types';
import { hookConfiguration, hookPresence, isFound, providerParts } from '../integrations/findings';

/**
 * `noProgram`: there is no hook, and no program to add one to either. `noSettings`: the program
 * has not made its settings folder yet, so there is nowhere to put a hook.
 */
export type HookPartState = HookPresence | 'noProgram' | 'noSettings';

export type ConnectionPart =
  | {
      kind: 'hook';
      provider: ProviderId;
      state: HookPartState;
      /** The configuration whose hook can be added or repaired now. */
      fixable: string | null;
    }
  | { kind: 'bridge'; state: BridgePresence };

export interface ConnectionParts {
  ready: ConnectionPart[];
  missing: ConnectionPart[];
  unknown: ConnectionPart[];
}

const GROUP: Record<ConnectionPart['state'], keyof ConnectionParts> = {
  installed: 'ready',
  current: 'ready',
  absent: 'missing',
  broken: 'missing',
  noProgram: 'missing',
  noSettings: 'missing',
  outdated: 'missing',
  missing: 'missing',
  unreadable: 'unknown',
  undetermined: 'unknown',
};

function hookPart(environment: EnvironmentView, provider: ProviderId): ConnectionPart {
  const hooks = hookPresence(environment, provider);
  const { program, extension } = providerParts(environment, provider);
  const unsure = program === 'undetermined' || extension === 'undetermined';
  const configurationId = hookConfiguration(environment, provider)?.configurationId ?? null;
  let state: HookPartState = hooks;
  if (hooks === 'absent') {
    if (!unsure && !isFound(environment, provider)) state = 'noProgram';
    else if (configurationId === null) state = 'noSettings';
  }
  const fixable = state === 'absent' || state === 'broken' ? configurationId : null;
  return { kind: 'hook', provider, state, fixable };
}

/** What the chosen providers need. The Bridge belongs to VS Code, so without it there is none. */
export function connectionParts(
  environment: EnvironmentView,
  providers: readonly ProviderId[],
): ConnectionParts {
  const { vsCode, bridge } = environment;
  const parts = providers.map((provider) => hookPart(environment, provider));
  if (vsCode !== 'notFound' || GROUP[bridge] === 'ready') {
    parts.push({ kind: 'bridge', state: bridge });
  }
  const groups: ConnectionParts = { ready: [], missing: [], unknown: [] };
  for (const part of parts) groups[GROUP[part.state]].push(part);
  return groups;
}
