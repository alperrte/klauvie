// Development-only sample data for the component gallery. Never imported by production code.
import { Activity, CircleDashed, Eye, History, Hourglass, Layers } from 'lucide-react';

import type { SegmentItem, SelectOption } from '../components/ui';
import type { Provider } from '../components/ui';
import type { StatusKind } from '../lib/status';

export type ProviderFilter = 'all' | Provider;
export type Category = 'all' | 'waiting' | 'review' | 'activity' | 'last-known' | 'other';

export const PROVIDER_COUNTS: Record<ProviderFilter, number> = { all: 10, claude: 7, codex: 3 };

export const CATEGORY_ITEMS: SegmentItem<Category>[] = [
  { value: 'all', label: 'Tümü', shortLabel: 'Tümü', icon: Layers, accent: 'primary', count: 10 },
  {
    value: 'waiting',
    label: 'Seni bekleyenler',
    shortLabel: 'Bekleyen',
    icon: Hourglass,
    accent: 'warning',
    count: 2,
    highlightCount: true,
  },
  {
    value: 'review',
    label: 'İncelemeye hazır',
    shortLabel: 'İnceleme',
    icon: Eye,
    accent: 'review',
    count: 2,
  },
  {
    value: 'activity',
    label: 'Etkinlik',
    shortLabel: 'Etkinlik',
    icon: Activity,
    accent: 'active',
    count: 3,
  },
  {
    value: 'last-known',
    label: 'Son bilinen',
    shortLabel: 'Son bilinen',
    icon: History,
    accent: 'secondary',
    count: 1,
  },
  {
    value: 'other',
    label: 'Diğer',
    shortLabel: 'Diğer',
    icon: CircleDashed,
    accent: 'secondary',
    count: 2,
  },
];

export interface FixtureNote {
  sequence: number;
  provider: Provider;
  project: string;
  status: StatusKind;
  says: string;
  time: string;
}

export const NOTES: FixtureNote[] = [
  {
    sequence: 0,
    provider: 'claude',
    project: 'klauvie',
    status: 'permission',
    says: 'İznini bekliyor. Karar senin.',
    time: '12:04',
  },
  {
    sequence: 1,
    provider: 'codex',
    project: 'notlar-api',
    status: 'question',
    says: 'Sana bir sorusu var.',
    time: '11:52',
  },
  {
    sequence: 2,
    provider: 'claude',
    project: 'klauvie-site',
    status: 'review',
    says: 'Durdu. Bir göz atar mısın?',
    time: '11:40',
  },
];

export const STATUS_KINDS: StatusKind[] = [
  'permission',
  'question',
  'attention',
  'review',
  'agents',
  'tasks',
  'activity',
  'stopped',
  'quiet',
  'unknown',
  'ended',
];

export type ProviderOption = SelectOption<ProviderFilter>;
