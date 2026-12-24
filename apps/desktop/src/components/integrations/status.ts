import {
  CircleAlert,
  CircleCheck,
  CircleDashed,
  CircleQuestionMark,
  Hourglass,
  LoaderCircle,
  ShieldQuestion,
  type LucideIcon,
} from 'lucide-react';

import type { ConnectionHealth, ConnectionStatus, Scope } from '../../api/types';
import type { MessageKey } from '../../i18n';

interface StatusSpec {
  icon: LucideIcon;
  tone: string;
}

/** Colour never stands alone: each status has its own icon and text. */
export const STATUS: Record<ConnectionStatus, StatusSpec> = {
  notInstalled: { icon: CircleDashed, tone: 'text-ink-muted' },
  undetermined: { icon: CircleQuestionMark, tone: 'text-ink-muted' },
  checking: { icon: LoaderCircle, tone: 'text-active' },
  waitingForActivity: { icon: Hourglass, tone: 'text-warning' },
  approvalNeeded: { icon: ShieldQuestion, tone: 'text-warning' },
  connected: { icon: CircleCheck, tone: 'text-active' },
  problem: { icon: CircleAlert, tone: 'text-error' },
};

export const HEALTH_KEY = {
  notChecked: 'integrations.health.notChecked',
  checking: 'integrations.health.checking',
  configured: 'integrations.health.configured',
  verified: 'integrations.health.verified',
  needsRepair: 'integrations.health.needsRepair',
  unknown: 'integrations.health.unknown',
  disconnected: 'integrations.health.disconnected',
} as const satisfies Record<ConnectionHealth, string>;

export const SCOPE_KEY = {
  user: 'integrations.scope.user',
  project: 'integrations.scope.project',
} as const satisfies Record<Scope, MessageKey>;
