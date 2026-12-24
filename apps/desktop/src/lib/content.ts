// Notification content (KL-010): the provider's own question and permission text. It is shown as
// received and never translated; only the labels around it come from the catalogs.
import type {
  NotificationContent,
  NotificationItem,
  PermissionOperation,
  QuestionView,
  SessionView,
} from '../api/types';
import type { I18n } from '../i18n';
import { isStillWaiting } from './sessions';

type PermissionContent = Extract<NotificationContent, { kind: 'permission' }>;

export function operationLabel(i18n: I18n, operation: PermissionOperation): string {
  return i18n.t(`content.operation.${operation}`);
}

/**
 * The short line on a desk note: the first question, or the permission's tool and what it acts
 * on. Undefined without content, so the note keeps its generic text.
 */
export function contentPreview(
  i18n: I18n,
  content: NotificationContent | null,
): string | undefined {
  if (content === null) return undefined;
  if (content.kind === 'questions') return content.questions[0]?.text;
  const subject = content.program ?? content.target ?? operationLabel(i18n, content.operation);
  return `${content.tool} · ${subject}`;
}

function questionText({ header, text, options }: QuestionView): string {
  const lines = options.map(({ label, description }) =>
    description ? `- ${label}: ${description}` : `- ${label}`,
  );
  return [header, text, ...lines].filter((line) => line !== null).join('\n');
}

/** The permission's known fields, in reading order; `mono` marks the provider's literal text. */
export function permissionFields(
  i18n: I18n,
  content: PermissionContent,
): { label: string; value: string; mono: boolean }[] {
  const { t } = i18n;
  return [
    { label: t('content.field.tool'), value: content.tool, mono: true },
    {
      label: t('content.field.operation'),
      value: operationLabel(i18n, content.operation),
      mono: false,
    },
    { label: t('content.field.program'), value: content.program, mono: true },
    { label: t('content.field.target'), value: content.target, mono: true },
    { label: t('content.field.detail'), value: content.detail, mono: false },
  ].filter((field): field is typeof field & { value: string } => field.value !== null);
}

/** The content as plain text for the clipboard: what the panel shows, nothing more. */
export function contentText(i18n: I18n, content: NotificationContent): string {
  if (content.kind === 'questions') return content.questions.map(questionText).join('\n\n');
  return permissionFields(i18n, content)
    .map(({ label, value }) => `${label}: ${value}`)
    .join('\n');
}

/** "+2 more questions" when a note previews only the first of several questions. */
export function moreQuestions(i18n: I18n, content: NotificationContent | null): string | undefined {
  if (content?.kind !== 'questions' || content.questions.length < 2) return undefined;
  return i18n.t('content.moreQuestions', { count: content.questions.length - 1 });
}

/**
 * How the content may be described. `waiting` only while the session is verified in this run and
 * still needs attention and the note is not dismissed; a resolved, dismissed or unknown case is
 * `past`, and a session from the previous run is `lastKnown`. The past tense is always true, so it
 * is the fallback whenever waiting cannot be shown.
 */
export type ContentTense = 'waiting' | 'past' | 'lastKnown';

export function contentTense(
  item: NotificationItem,
  session: SessionView | undefined,
): ContentTense {
  if (session?.freshness === 'lastKnown') return 'lastKnown';
  if (session !== undefined && item.dismissedAt === null && isStillWaiting(item, session)) {
    return 'waiting';
  }
  return 'past';
}

/** The heading above the content: "Question waiting for your answer", "Permission it asked for". */
export function contentLead(i18n: I18n, content: NotificationContent, tense: ContentTense): string {
  if (content.kind === 'questions') {
    return i18n.t(`content.questions.${tense}`, { count: content.questions.length });
  }
  return i18n.t(`content.permission.${tense}`);
}
