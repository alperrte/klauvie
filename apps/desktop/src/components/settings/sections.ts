/** The sections of the Settings screen, in the order they are listed. */
export const SETTINGS_SECTIONS = [
  'general',
  'vie',
  'notifications',
  'integrations',
  'privacy',
  'about',
] as const;

export type SettingsSection = (typeof SETTINGS_SECTIONS)[number];
