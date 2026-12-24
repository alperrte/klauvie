import { Languages } from 'lucide-react';

import {
  LANGUAGE_NAMES,
  LANGUAGE_PREFERENCES,
  setLanguagePreference,
  useI18n,
  useLanguagePreference,
  type LanguagePreference,
} from '../../i18n';
import { Icon, Select, type SelectOption } from '../ui';

/** The language of Klauvie's windows and tray menu. */
export function LanguageField() {
  const { t } = useI18n();
  const preference = useLanguagePreference();
  const names: Record<LanguagePreference, string> = {
    ...LANGUAGE_NAMES,
    system: t('language.system'),
  };
  const options = LANGUAGE_PREFERENCES.map((value): SelectOption<LanguagePreference> => ({
    value,
    label: names[value],
    leading: <Icon icon={Languages} size={18} className="text-ink-muted" />,
  }));
  return (
    <div className="vset-group">
      <span className="vset-legend" aria-hidden="true">
        {t('language.label')}
      </span>
      <Select
        label={t('language.label')}
        options={options}
        value={preference}
        onChange={setLanguagePreference}
      />
      <p className="vset-hint">{t('settings.languageHint')}</p>
    </div>
  );
}
