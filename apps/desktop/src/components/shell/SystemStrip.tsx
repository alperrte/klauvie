import { useState } from 'react';
import { Bell, OctagonAlert, TriangleAlert, X, type LucideIcon } from 'lucide-react';

import { useI18n } from '../../i18n';
import { cn } from '../../lib/cn';
import { Button, Icon, IconButton, InfoText, useDisclosure } from '../ui';
import type { StripAction, StripItem } from './health';

const TONE_ICON: Record<StripItem['tone'], LucideIcon> = {
  error: OctagonAlert,
  warning: TriangleAlert,
  secondary: Bell,
};

const TONE_CLASS: Record<StripItem['tone'], string> = {
  error: 'text-error',
  warning: 'text-warning',
  secondary: 'text-ink-muted',
};

export interface SystemStripProps {
  items: readonly StripItem[];
  onAction: (action: StripAction) => void;
  /** An action is running (e.g. retry): its button is disabled until it settles. */
  busy?: boolean;
}

function Details({ detail }: { detail: string }) {
  const { t } = useI18n();
  const { triggerProps, panelProps } = useDisclosure();
  return (
    <>
      <Button size="sm" variant="ghost" {...triggerProps}>
        {t('common.details')}
      </Button>
      <InfoText {...panelProps}>
        <span className="mono-text">{detail}</span>
      </InfoText>
    </>
  );
}

function Row({ item, onAction, busy }: { item: StripItem } & Omit<SystemStripProps, 'items'>) {
  const { t } = useI18n();
  return (
    <div className="strip-row">
      <Icon
        icon={TONE_ICON[item.tone]}
        size={18}
        className={cn('strip-icon', TONE_CLASS[item.tone])}
      />
      <div className="strip-text">
        <p className="strip-title">{item.title}</p>
        {item.body && <p className="strip-body">{item.body}</p>}
        {item.detail && <Details detail={item.detail} />}
      </div>
      <div className="strip-actions">
        {item.actions.includes('retry') && (
          <Button size="sm" disabled={busy === true} onClick={() => onAction('retry')}>
            {t('common.retry')}
          </Button>
        )}
        {item.actions.includes('integrations') && (
          <Button size="sm" onClick={() => onAction('integrations')}>
            {t('strip.goToIntegrations')}
          </Button>
        )}
        {item.actions.includes('showUpdate') && (
          <Button size="sm" onClick={() => onAction('showUpdate')}>
            {t('strip.update.show')}
          </Button>
        )}
        {item.actions.includes('hideUpdate') && (
          <IconButton
            icon={X}
            size="sm"
            label={t('strip.dismiss')}
            onClick={() => onAction('hideUpdate')}
          />
        )}
        {item.actions.includes('acknowledge') && (
          <IconButton
            icon={X}
            size="sm"
            label={t('strip.dismiss')}
            onClick={() => onAction('acknowledge')}
          />
        )}
      </div>
    </div>
  );
}

/**
 * System strip (§9.2): only the most important item is shown; the others open with "+N". It sits
 * above the segment bar and never moves focus by itself.
 */
export function SystemStrip({ items, onAction, busy = false }: SystemStripProps) {
  const { t } = useI18n();
  const [expanded, setExpanded] = useState(false);
  const [first, ...rest] = items;
  if (!first) return null;
  return (
    <section aria-label={t('strip.label')} className="strip">
      <Row item={first} onAction={onAction} busy={busy} />
      {rest.length > 0 && (
        <>
          <button
            type="button"
            className="strip-more tnum"
            aria-expanded={expanded}
            aria-label={t('strip.more', { count: rest.length })}
            onClick={() => setExpanded((value) => !value)}
          >
            +{rest.length}
          </button>
          {expanded &&
            rest.map((item) => <Row key={item.id} item={item} onAction={onAction} busy={busy} />)}
        </>
      )}
    </section>
  );
}
