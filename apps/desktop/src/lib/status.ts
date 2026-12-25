import {
  Activity,
  Bell,
  CircleDashed,
  CircleEllipsis,
  CircleOff,
  CircleStop,
  Eye,
  Hand,
  MessageCircleQuestion,
  Network,
  SquareTerminal,
  type LucideIcon,
} from 'lucide-react';

import type { I18n } from '../i18n';

/** Session status kinds shown in the UI (DASHBOARD §4). */
export type StatusKind =
  | 'permission'
  | 'question'
  | 'attention'
  | 'review'
  | 'agents'
  | 'tasks'
  | 'activity'
  | 'stopped'
  | 'quiet'
  | 'unknown'
  | 'ended';

export type StatusTone = 'warning' | 'review' | 'active' | 'secondary';

export interface StatusSpec {
  icon: LucideIcon;
  tone: StatusTone;
}

/**
 * Status → icon and colour; the label comes from the catalog (`status.<kind>`). "Ready to review"
 * is never green or a check mark (a `Stop` is not success), and activity is never presented as
 * "working" or "live".
 */
export const STATUS: Record<StatusKind, StatusSpec> = {
  permission: { icon: Hand, tone: 'warning' },
  question: { icon: MessageCircleQuestion, tone: 'warning' },
  attention: { icon: Bell, tone: 'warning' },
  review: { icon: Eye, tone: 'review' },
  agents: { icon: Network, tone: 'active' },
  tasks: { icon: SquareTerminal, tone: 'active' },
  activity: { icon: Activity, tone: 'active' },
  stopped: { icon: CircleStop, tone: 'secondary' },
  quiet: { icon: CircleEllipsis, tone: 'secondary' },
  unknown: { icon: CircleDashed, tone: 'secondary' },
  ended: { icon: CircleOff, tone: 'secondary' },
};

/** Label for a status; activity carries its category ("Recent activity: File edit"). */
export function statusLabel(i18n: I18n, kind: StatusKind, activityCategory?: string): string {
  if (kind === 'activity' && activityCategory) {
    return i18n.t('status.activityWith', { activity: activityCategory });
  }
  return i18n.t(`status.${kind}`);
}

export const TONE_CLASS: Record<StatusTone, string> = {
  warning: 'text-warning',
  review: 'text-review',
  active: 'text-active',
  secondary: 'text-ink-muted',
};
