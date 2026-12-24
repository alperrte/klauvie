import { useState } from 'react';

import { api, errorMessage, toAppError } from '../../api/client';
import type { AppError, UpdateView } from '../../api/types';
import { useI18n, type I18n } from '../../i18n';
import { readLastCheck, storeLastCheck } from '../../lib/lastCheck';
import { absolute, relative, useNow } from '../../lib/time';
import { Button } from '../ui';

type Answer = { view: UpdateView } | { error: AppError };

function answerText(i18n: I18n, answer: Answer): string {
  if ('error' in answer) return errorMessage(i18n, answer.error);
  const { view } = answer;
  if (view.kind !== 'newer') return i18n.t(`settings.updates.${view.kind}`);
  return i18n.t(view.prerelease ? 'settings.updates.newerTrial' : 'settings.updates.newer', {
    version: view.version,
  });
}

/** Asks GitHub for the published versions, only when the button is pressed. Installs nothing. */
export function UpdateCheck() {
  const i18n = useI18n();
  const { t } = i18n;
  const [checking, setChecking] = useState(false);
  const [answer, setAnswer] = useState<Answer | null>(null);
  const [checkedAt, setCheckedAt] = useState(() => readLastCheck());
  const now = useNow();

  const check = async () => {
    setChecking(true);
    setAnswer(null);
    try {
      const view = await api.checkForUpdates();
      const at = Date.now();
      storeLastCheck(at);
      setCheckedAt(at);
      setAnswer({ view });
    } catch (error) {
      setAnswer({ error: toAppError(error) });
    } finally {
      setChecking(false);
    }
  };

  return (
    <div className="vset-group settings-action">
      <h3 className="vset-legend">{t('settings.updates.title')}</h3>
      <p className="vset-hint">{t('settings.updates.hint')}</p>
      <Button disabled={checking} onClick={() => void check()}>
        {t(checking ? 'settings.updates.checking' : 'settings.updates.check')}
      </Button>
      <p className="settings-answer" role="status">
        {answer && answerText(i18n, answer)}
      </p>
      <p className="vset-hint">
        {checkedAt === null ? (
          t('settings.updates.never')
        ) : (
          <time dateTime={new Date(checkedAt).toISOString()} title={absolute(i18n, checkedAt)}>
            {t('settings.updates.last', { when: relative(i18n, checkedAt, now) })}
          </time>
        )}
      </p>
    </div>
  );
}
