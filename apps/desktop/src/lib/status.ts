import {
  Activity,
  Bell,
  CircleDashed,
  CircleOff,
  Eye,
  Hand,
  MessageCircleQuestion,
  type LucideIcon,
} from 'lucide-react';

/** Session status kinds shown in the UI (DASHBOARD §4). */
export type StatusKind =
  'permission' | 'question' | 'attention' | 'review' | 'activity' | 'unknown' | 'ended';

export type StatusTone = 'warning' | 'review' | 'active' | 'secondary';

export interface StatusSpec {
  icon: LucideIcon;
  tone: StatusTone;
  label: string;
}

/**
 * Status → icon, colour and label. "İncelemeye hazır" is never green or a check mark (a `Stop`
 * is not success), and activity is never presented as "working" or "live".
 */
export const STATUS: Record<StatusKind, StatusSpec> = {
  permission: { icon: Hand, tone: 'warning', label: 'İzin bekliyor' },
  question: { icon: MessageCircleQuestion, tone: 'warning', label: 'Yanıtını bekliyor' },
  attention: { icon: Bell, tone: 'warning', label: 'İlgini bekliyor' },
  review: { icon: Eye, tone: 'review', label: 'İncelemeye hazır' },
  activity: { icon: Activity, tone: 'active', label: 'Son etkinlik' },
  unknown: { icon: CircleDashed, tone: 'secondary', label: 'Durum bilinmiyor' },
  ended: { icon: CircleOff, tone: 'secondary', label: 'Oturum sona erdi' },
};

/** Label for a status; activity carries its category ("Son etkinlik: Dosya düzenleme"). */
export function statusLabel(kind: StatusKind, activityCategory?: string): string {
  if (kind === 'activity' && activityCategory) return `Son etkinlik: ${activityCategory}`;
  return STATUS[kind].label;
}

export const TONE_CLASS: Record<StatusTone, string> = {
  warning: 'text-warning',
  review: 'text-review',
  active: 'text-active',
  secondary: 'text-ink-muted',
};
