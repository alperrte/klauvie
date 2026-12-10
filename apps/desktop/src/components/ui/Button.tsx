import type { ComponentPropsWithRef, MouseEvent, ReactNode } from 'react';
import type { LucideIcon } from 'lucide-react';

import { cn } from '../../lib/cn';
import { Icon } from './Icon';

export type ButtonVariant = 'base' | 'primary' | 'ghost';
export type ButtonSize = 'md' | 'sm';

type NativeButton = Omit<ComponentPropsWithRef<'button'>, 'disabled' | 'children'>;

export interface ButtonProps extends NativeButton {
  variant?: ButtonVariant;
  size?: ButtonSize;
  icon?: LucideIcon;
  /**
   * Disabled buttons stay focusable and announce `aria-disabled` so the reason written next to
   * them can be reached. Clicks are ignored.
   */
  disabled?: boolean;
  children?: ReactNode;
}

export function Button({
  variant = 'base',
  size = 'md',
  icon,
  disabled = false,
  className,
  onClick,
  children,
  type = 'button',
  ...rest
}: ButtonProps) {
  const handleClick = (event: MouseEvent<HTMLButtonElement>) => {
    if (disabled) {
      event.preventDefault();
      return;
    }
    onClick?.(event);
  };

  return (
    <button
      {...rest}
      type={type}
      aria-disabled={disabled || undefined}
      onClick={handleClick}
      className={cn('btn', `btn-${variant}`, `btn-${size}`, className)}
    >
      {icon && <Icon icon={icon} size={size === 'sm' ? 15 : 16} />}
      {children}
    </button>
  );
}

export interface IconButtonProps extends Omit<ButtonProps, 'children' | 'icon'> {
  icon: LucideIcon;
  /** Names the action, e.g. "Paneli kapat". Required: the button has no visible text. */
  label: string;
}

/** Square icon-only button (40 px, or 32 px when `size="sm"`). */
export function IconButton({
  icon,
  label,
  variant = 'ghost',
  className,
  ...rest
}: IconButtonProps) {
  return (
    <Button
      {...rest}
      variant={variant}
      aria-label={label}
      className={cn('btn-icon', className)}
      icon={icon}
    />
  );
}
