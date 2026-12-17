import { SlidersHorizontal } from 'lucide-react';

import { useI18n } from '../../i18n';
import { IconButton } from '../ui';

export interface VieSettingsButtonProps {
  /** Vie's settings are open in the side panel. */
  open: boolean;
  onToggle: () => void;
}

/** Opens Vie's settings (nickname, liveliness, voice and motion switches) in the side panel. */
export function VieSettingsButton({ open, onToggle }: VieSettingsButtonProps) {
  const { t } = useI18n();
  return (
    <IconButton
      icon={SlidersHorizontal}
      label={t('vieSettings.open')}
      aria-expanded={open}
      onClick={onToggle}
    />
  );
}
