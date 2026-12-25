import { cn } from '../../lib/cn';

export type Provider = 'claude' | 'codex';
export type ProviderMarkSize = 20 | 22 | 24 | 36 | 40;

export const PROVIDER_NAME: Record<Provider, string> = {
  claude: 'Claude Code',
  codex: 'Codex',
};

/** Klauvie's own drawings on a 24 px grid, not the providers' logos. The signs are cut out. */
const SHAPE: Record<Provider, string> = {
  // A soft speech bubble with a growing thought.
  claude:
    'M12 2.2C18.2 2.2 22.4 6 22.4 11C22.4 16 18.2 19.7 12.2 19.7C11 19.7 9.9 19.6 8.9 19.3C7.7 20.6 5.9 21.7 3.7 21.8C3.1 21.8 2.9 21.2 3.2 20.8C4 19.7 4.4 18.6 4.4 17.3C2.7 15.7 1.6 13.5 1.6 11C1.6 6 5.8 2.2 12 2.2Z' +
    'M5.7 11a1.35 1.35 0 1 0 2.7 0a1.35 1.35 0 1 0 -2.7 0Z' +
    'M10.05 11a1.65 1.65 0 1 0 3.3 0a1.65 1.65 0 1 0 -3.3 0Z' +
    'M14.9 11a1.95 1.95 0 1 0 3.9 0a1.95 1.95 0 1 0 -3.9 0Z',
  // A soft tile with code brackets.
  codex:
    'M8.4 1.9h7.2a6.5 6.5 0 0 1 6.5 6.5v7.2a6.5 6.5 0 0 1 -6.5 6.5h-7.2a6.5 6.5 0 0 1 -6.5 -6.5v-7.2a6.5 6.5 0 0 1 6.5 -6.5Z' +
    'M8.33 7.33L4.93 11.13A1.3 1.3 0 0 0 4.93 12.87L8.33 16.67A1.3 1.3 0 0 0 10.27 14.93L7.64 12L10.27 9.07A1.3 1.3 0 0 0 8.33 7.33Z' +
    'M15.67 7.33L19.07 11.13A1.3 1.3 0 0 1 19.07 12.87L15.67 16.67A1.3 1.3 0 0 1 13.73 14.93L16.36 12L13.73 9.07A1.3 1.3 0 0 1 15.67 7.33Z',
};

export interface ProviderMarkProps {
  provider: Provider;
  size?: ProviderMarkSize;
  /** `paper` draws in ink for post-it notes. */
  surface?: 'dark' | 'paper';
  className?: string;
}

/**
 * The two marks differ by outline and sign, not by colour alone. Always decorative: the
 * provider's name is written next to it.
 */
export function ProviderMark({ provider, size, surface = 'dark', className }: ProviderMarkProps) {
  const paper = surface === 'paper';
  const pixels = size ?? (paper ? 22 : 36);
  return (
    <svg
      viewBox="0 0 24 24"
      width={pixels}
      height={pixels}
      aria-hidden="true"
      focusable="false"
      className={cn(paper ? 'pmark-paper' : 'pmark', `pmark-${provider}`, className)}
    >
      <path fill="currentColor" fillRule="evenodd" d={SHAPE[provider]} />
    </svg>
  );
}
