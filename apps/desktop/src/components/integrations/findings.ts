// Reads one provider's part out of the environment scan. Every answer itself comes from Rust.
import type {
  BridgePresence,
  EnvironmentView,
  FoundConfigurationView,
  HookPresence,
  Presence,
  ProviderId,
} from '../../api/types';

/** Any single answer of the scan. */
export type Finding = Presence | BridgePresence | HookPresence;

/** Where a provider can run: as a program, in VS Code, or both. */
export function providerParts(environment: EnvironmentView, provider: ProviderId) {
  return provider === 'claude'
    ? { program: environment.claudeCode, extension: environment.claudeCodeExtension }
    : { program: environment.codex, extension: environment.codexExtension };
}

export function isFound(environment: EnvironmentView, provider: ProviderId): boolean {
  const { program, extension } = providerParts(environment, provider);
  return program === 'found' || extension === 'found';
}

/** What needs care comes first; a hook that is there matters more than one that is not. */
const HOOK_ORDER: readonly HookPresence[] = ['broken', 'installed', 'unreadable', 'absent'];

/** The user's own settings cover every project, so they speak before a single project's. */
const scopeOrder = ({ scope }: FoundConfigurationView) => (scope === 'user' ? 0 : 1);

/** The configuration that speaks for a provider's hooks; undefined when it has none. */
export function hookConfiguration(
  environment: EnvironmentView,
  provider: ProviderId,
): FoundConfigurationView | undefined {
  return environment.configurations
    .filter((item) => item.provider === provider)
    .sort(
      (a, b) =>
        HOOK_ORDER.indexOf(a.hooks) - HOOK_ORDER.indexOf(b.hooks) || scopeOrder(a) - scopeOrder(b),
    )[0];
}

export function hookPresence(environment: EnvironmentView, provider: ProviderId): HookPresence {
  const hooks = hookConfiguration(environment, provider)?.hooks ?? 'absent';
  // A folder that could not be read may hold the hook.
  return hooks === 'absent' && environment.unreadable.includes(provider) ? 'unreadable' : hooks;
}
