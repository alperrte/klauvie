import { cn } from '../../lib/cn';

export type Provider = 'claude' | 'codex';
export type ProviderMarkSize = 20 | 24 | 36 | 40;

export const PROVIDER_NAME: Record<Provider, string> = {
  claude: 'Claude Code',
  codex: 'Codex',
};

export interface ProviderMarkProps {
  provider: Provider;
  size?: ProviderMarkSize;
  /** `paper` draws the outlined mark used on post-it notes. */
  surface?: 'dark' | 'paper';
  className?: string;
}

/**
 * Provisional CC/Cx monogram (DASHBOARD §8). Not a provider logo. Claude is a rounded square,
 * Codex a circle, so the two differ by shape and letters, not colour alone. Always decorative; the letters are drawn by CSS (data-letters) so they are not text content:
 * the provider name is written next to it.
 */
export function ProviderMark({
  provider,
  size = 36,
  surface = 'dark',
  className,
}: ProviderMarkProps) {
  const letters = provider === 'claude' ? 'CC' : 'Cx';
  if (surface === 'paper') {
    return (
      <span
        aria-hidden="true"
        data-letters={letters}
        className={cn('pmark-paper', `pmark-${provider}`, className)}
      />
    );
  }
  return (
    <span
      aria-hidden="true"
      data-letters={letters}
      className={cn('pmark', `pmark-${provider}`, className)}
      style={{ width: size, height: size, fontSize: Math.max(10, Math.round(size * 0.4)) }}
    />
  );
}
