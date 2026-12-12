import { useId } from 'react';

import type { NotificationContent, QuestionView } from '../../api/types';
import { useI18n } from '../../i18n';
import { contentLead, operationLabel, type ContentTense } from '../../lib/content';

/** Questions a hover preview lists before it says how many more there are. */
const COMPACT_QUESTIONS = 2;

function Question({ question }: { question: QuestionView }) {
  const { t } = useI18n();
  return (
    <li className="nq">
      {question.header && <span className="nq-header">{question.header}</span>}
      <p className="nq-text">{question.text}</p>
      {question.multiSelect !== null && (
        <p className="nq-mode">
          {question.multiSelect ? t('content.multiSelect') : t('content.singleSelect')}
        </p>
      )}
      {question.options.length > 0 && (
        <ul className="nq-options" aria-label={t('content.options')}>
          {question.options.map((option, index) => (
            <li key={index}>
              <span className="nq-label">{option.label}</span>
              {option.description && (
                <>
                  {' '}
                  <span className="nq-desc">{option.description}</span>
                </>
              )}
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}

function Field({ label, value, mono }: { label: string; value: string | null; mono?: boolean }) {
  if (value === null) return null;
  return (
    <div>
      <dt>{label}</dt>
      <dd className={mono ? 'mono-text' : undefined}>{value}</dd>
    </div>
  );
}

/**
 * The notification's own content in the detail panel (KL-010): every question with its options,
 * or the permission's safe summary. Read-only: nothing here answers or approves. The provider's
 * text is shown as received; the heading's tense never claims a wait that is over.
 */
export function NoteContent({
  content,
  tense,
  compact = false,
}: {
  content: NotificationContent;
  tense: ContentTense;
  /** The hover preview: the first questions only, without the explanatory notes. */
  compact?: boolean;
}) {
  const i18n = useI18n();
  const { t } = i18n;
  const leadId = useId();
  const Lead = compact ? 'p' : 'h4';
  const shown =
    content.kind === 'questions'
      ? content.questions.slice(0, compact ? COMPACT_QUESTIONS : undefined)
      : [];
  const hidden = content.kind === 'questions' ? content.questions.length - shown.length : 0;
  return (
    <section className="ncontent" aria-labelledby={leadId}>
      <Lead id={leadId} className="ncontent-lead">
        {contentLead(i18n, content, tense)}
      </Lead>
      {content.kind === 'questions' ? (
        <ol className="nq-list">
          {shown.map((question, index) => (
            <Question key={index} question={question} />
          ))}
          {hidden > 0 && (
            <li className="nq-more">{t('content.moreQuestions', { count: hidden })}</li>
          )}
        </ol>
      ) : (
        <dl className="nperm">
          <Field label={t('content.field.tool')} value={content.tool} mono />
          <Field
            label={t('content.field.operation')}
            value={operationLabel(i18n, content.operation)}
          />
          <Field label={t('content.field.program')} value={content.program} mono />
          <Field label={t('content.field.target')} value={content.target} mono />
          <Field label={t('content.field.detail')} value={content.detail} />
        </dl>
      )}
      {content.truncated && <p className="ncontent-note">{t('content.truncated')}</p>}
      {!compact && <p className="ncontent-note">{t('content.readOnly')}</p>}
    </section>
  );
}
