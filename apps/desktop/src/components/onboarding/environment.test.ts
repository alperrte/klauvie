import { act, renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import type { EnvironmentView, HookPresence } from '../../api/types';
import { connectionParts } from './connectionParts';
import { hookConfiguration, hookPresence, isFound } from '../integrations/findings';
import {
  parseProviderChoice,
  PROVIDER_CHOICE_KEY,
  setProviderChoice,
  useProviderChoice,
} from './providerChoice';

const environment = (
  hooks: HookPresence[],
  patch: Partial<EnvironmentView> = {},
): EnvironmentView => ({
  claudeCode: 'notFound',
  claudeCodeExtension: 'notFound',
  codex: 'found',
  codexExtension: 'notFound',
  vsCode: 'notFound',
  bridge: 'missing',
  bridgeTargets: [],
  configurations: hooks.map((item, index) => ({
    provider: 'claude',
    configurationId: String(index),
    scope: 'user',
    hooks: item,
  })),
  unreadable: [],
  ...patch,
});

describe('connectionParts', () => {
  const states = (patch: Partial<EnvironmentView>) => {
    const parts = connectionParts(environment([], patch), ['claude', 'codex']);
    return [parts.ready, parts.missing, parts.unknown].map((group) =>
      group.map((part) => part.state),
    );
  };

  it('names a missing program only when it looked everywhere', () => {
    expect(states({ codex: 'notFound' })).toEqual([[], ['noProgram', 'noProgram'], []]);
    const unsure = { claudeCodeExtension: 'undetermined' } as const;
    expect(states(unsure)).toEqual([[], ['noSettings', 'noSettings'], []]);
  });

  it('offers a hook only where there are settings to put it in', () => {
    const fixable = (hooks: HookPresence[], patch: Partial<EnvironmentView> = {}) =>
      connectionParts(environment(hooks, { claudeCode: 'found', ...patch }), ['claude']);
    expect(fixable(['absent']).missing).toMatchObject([{ state: 'absent', fixable: '0' }]);
    expect(fixable(['installed', 'broken']).missing).toMatchObject([
      { state: 'broken', fixable: '1' },
    ]);
    expect(fixable([]).missing).toMatchObject([{ state: 'noSettings', fixable: null }]);
    expect(fixable(['installed']).ready).toMatchObject([{ state: 'installed', fixable: null }]);
    expect(fixable(['absent'], { claudeCode: 'notFound' }).missing).toMatchObject([
      { state: 'noProgram', fixable: null },
    ]);
  });

  it('lists the Bridge where VS Code is, may be, or the Bridge itself was seen', () => {
    expect(states({ bridge: 'current' })[0]).toEqual(['current']);
    expect(states({ vsCode: 'found', bridge: 'outdated' })[1]).toContain('outdated');
    expect(
      states({ vsCode: 'undetermined', bridge: 'undetermined', unreadable: ['codex'] }),
    ).toEqual([[], ['noProgram'], ['unreadable', 'undetermined']]);
  });
});

describe('findings', () => {
  it('counts a provider that lives only in VS Code as found', () => {
    const view = environment([], { claudeCodeExtension: 'found' });
    expect(isFound(view, 'claude')).toBe(true);
    expect(isFound(environment([]), 'claude')).toBe(false);
    expect(isFound(environment([], { claudeCode: 'undetermined' }), 'claude')).toBe(false);
  });

  it('lets the configuration that needs care speak for the provider', () => {
    expect(hookPresence(environment(['absent', 'installed']), 'claude')).toBe('installed');
    expect(hookPresence(environment(['installed', 'broken']), 'claude')).toBe('broken');
    expect(hookPresence(environment(['installed']), 'codex')).toBe('absent');
  });

  it('prefers the settings of the user over those of one project', () => {
    const view = environment(['absent', 'absent']);
    view.configurations[0]!.scope = 'project';
    expect(hookConfiguration(view, 'claude')?.configurationId).toBe('1');
  });

  it('does not call a hook absent where a folder could not be read', () => {
    const unreadable = { unreadable: ['claude'] } satisfies Partial<EnvironmentView>;
    expect(hookPresence(environment(['absent'], unreadable), 'claude')).toBe('unreadable');
    expect(hookPresence(environment(['installed'], unreadable), 'claude')).toBe('installed');
  });
});

describe('provider choice', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    setProviderChoice([]);
    window.localStorage.clear();
  });

  it('tells "nothing picked yet" from "none", and drops what it does not know', () => {
    expect(parseProviderChoice(null)).toBeNull();
    expect(parseProviderChoice('{broken')).toBeNull();
    expect(parseProviderChoice('"claude"')).toBeNull();
    expect(parseProviderChoice('[]')).toEqual([]);
    expect(parseProviderChoice('["codex","other",7,"claude"]')).toEqual(['claude', 'codex']);
  });

  it('keeps the choice of this run when it cannot be stored', () => {
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('full');
    });
    const { result } = renderHook(() => useProviderChoice());
    act(() => setProviderChoice(['codex']));
    expect(result.current).toEqual(['codex']);
    expect(window.localStorage.getItem(PROVIDER_CHOICE_KEY)).toBeNull();
  });
});
