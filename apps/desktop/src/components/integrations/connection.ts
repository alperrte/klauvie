// Groups provider configurations for the Integrations screen (DESKTOP.md "PanelTrust"). The
// status itself comes from Rust; nothing here decides whether something is connected.
import type {
  Capability,
  ConnectionStatus,
  ProviderId,
  Scope,
  TrustCandidateView,
  TrustRecordView,
  TrustView,
} from '../../api/types';

export interface Entry {
  provider: ProviderId;
  configurationId: string;
  scope: Scope | null;
  directory: string;
  /** The configuration as found on this computer now, with its live check. */
  candidate: TrustCandidateView | null;
  /** The stored approval, if any; valid or not. */
  record: TrustRecordView | null;
  state: ConnectionStatus;
}

export interface ProviderGroup {
  provider: ProviderId;
  /** What the provider card shows: its main configuration, or why there is none. */
  state: ConnectionStatus;
  /** The configuration the provider card speaks for; null when none was found. */
  main: Entry | null;
  /** Project-specific and further configurations, each with its own state. */
  others: Entry[];
}

export const PROVIDERS: readonly ProviderId[] = ['claude', 'codex'];

/**
 * Events a connected approval could add: the contract allows them on the approved surface and
 * the user has not selected them. They stay unused until the user approves them (AGENTS.md).
 */
export function unselectedEvents({ candidate, record, state }: Entry): Capability[] {
  const surface = record?.surface;
  if (state !== 'connected' || !candidate || !surface) return [];
  return candidate.capabilities
    .filter((option) => option[surface] && !record.selected.includes(option.capability))
    .map((option) => option.capability);
}

const key = (provider: ProviderId, id: string) => `${provider}:${id}`;

/** Lower ranks lead: the provider card speaks for the most relevant configuration. */
function rank(entry: Entry): number {
  const approved = entry.record !== null;
  const user = entry.scope === 'user';
  if (approved && user) return 0;
  if (approved) return 1;
  if (user) return 2;
  return 3;
}

/** One group per provider, always both, each configuration exactly once. */
export function providerGroups(trust: TrustView): ProviderGroup[] {
  const entries = new Map<string, Entry>();
  for (const candidate of trust.candidates) {
    entries.set(key(candidate.provider, candidate.configurationId), {
      provider: candidate.provider,
      configurationId: candidate.configurationId,
      scope: candidate.scope,
      directory: candidate.directory,
      candidate,
      record: null,
      state: candidate.status,
    });
  }
  for (const record of trust.records) {
    const id = key(record.provider, record.configurationId);
    const found = entries.get(id);
    if (found) found.record = record;
    else
      entries.set(id, {
        provider: record.provider,
        configurationId: record.configurationId,
        scope: record.scope,
        directory: record.directory,
        candidate: null,
        record,
        state: record.status,
      });
  }

  return PROVIDERS.map((provider) => {
    const list = [...entries.values()]
      .filter((entry) => entry.provider === provider)
      .sort((a, b) => rank(a) - rank(b) || a.directory.localeCompare(b.directory));
    const main = list[0] ?? null;
    const absent = trust.unreadable.includes(provider) ? 'undetermined' : 'notInstalled';
    return { provider, state: main?.state ?? absent, main, others: list.slice(1) };
  });
}
