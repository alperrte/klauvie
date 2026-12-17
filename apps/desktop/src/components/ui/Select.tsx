import {
  Fragment,
  useEffect,
  useId,
  useRef,
  useState,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
} from 'react';
import { Check, ChevronDown } from 'lucide-react';

import { useI18n } from '../../i18n';
import { cn } from '../../lib/cn';
import { Icon } from './Icon';
import { usePopover } from './usePopover';

export interface SelectOption<V extends string = string> {
  value: V;
  label: string;
  /** Decorative mark or icon before the label. */
  leading?: ReactNode;
  count?: number;
  /** Draw a separator below this option (e.g. after "All providers"). */
  separatorAfter?: boolean;
}

export interface SelectProps<V extends string = string> {
  /** Field name, read with the value: "Provider, All providers". Visually hidden. */
  label: string;
  options: readonly SelectOption<V>[];
  value: V;
  onChange: (value: V) => void;
  /** Accessible wording for a count, e.g. `(n) => \`${n} sessions\``. */
  formatCount?: (count: number) => string;
  /** Trigger shows only the leading mark (narrow window); the name stays in the accessible name. */
  compact?: boolean;
  disabled?: boolean;
  className?: string;
}

const TYPEAHEAD_RESET_MS = 500;

/** Shared single-select list (DASHBOARD §7.4, WAI-ARIA select-only combobox / listbox). */
export function Select<V extends string>({
  label,
  options,
  value,
  onChange,
  formatCount = String,
  compact = false,
  disabled = false,
  className,
}: SelectProps<V>) {
  const { t, lowercase: lower } = useI18n();
  const id = useId();
  const labelId = `${id}-label`;
  const valueId = `${id}-value`;
  const listId = `${id}-list`;
  const { open, mounted, show, hide, anchorRef, triggerRef, popoverRef } = usePopover();
  const optionRefs = useRef<(HTMLDivElement | null)[]>([]);
  const typeahead = useRef({ text: '', at: 0 });
  // The chosen value, not a finished sentence: the announcement is written in the current language
  // on every render, so switching the language (this is also the language picker) never leaves it
  // in the old one.
  const [announced, setAnnounced] = useState<V | null>(null);

  const selectedIndex = Math.max(
    0,
    options.findIndex((option) => option.value === value),
  );
  const selected = options[selectedIndex];
  const announcedOption = options.find((option) => option.value === announced);
  const announcement = announcedOption
    ? t('common.selected', { label: announcedOption.label })
    : '';

  // Focus the selected option when the list opens (keyboard or pointer).
  useEffect(() => {
    if (!open) return;
    const target = optionRefs.current[selectedIndex] ?? popoverRef.current;
    target?.focus();
    // Only on open: later focus moves are driven by the keyboard handler.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const focusOption = (index: number) => optionRefs.current[index]?.focus();
  const currentIndex = () =>
    optionRefs.current.findIndex((element) => element === document.activeElement);

  const choose = (index: number) => {
    const option = options[index];
    if (!option) return;
    hide({ returnFocus: true });
    if (option.value !== value) onChange(option.value);
    setAnnounced(option.value);
  };

  const onTriggerKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (disabled) return;
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      show();
    }
  };

  const onTriggerClick = () => {
    if (disabled) return;
    if (open) hide({ returnFocus: true });
    else show();
  };

  const findByText = (from: number, text: string) => {
    for (let step = 1; step <= options.length; step++) {
      const index = (from + step) % options.length;
      const option = options[index];
      if (option && lower(option.label).startsWith(text)) return index;
    }
    return -1;
  };

  const onListKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const index = currentIndex();
    const last = options.length - 1;
    switch (event.key) {
      case 'ArrowDown':
        event.preventDefault();
        focusOption(Math.min(index + 1, last));
        return;
      case 'ArrowUp':
        event.preventDefault();
        focusOption(Math.max(index - 1, 0));
        return;
      case 'Home':
        event.preventDefault();
        focusOption(0);
        return;
      case 'End':
        event.preventDefault();
        focusOption(last);
        return;
      case 'Enter':
      case ' ':
        event.preventDefault();
        if (index >= 0) choose(index);
        return;
      case 'Escape':
        // Handled here: an open drawer must not also close.
        event.preventDefault();
        hide({ returnFocus: true });
        return;
      case 'Tab':
        hide();
        return;
    }
    if (event.key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey) {
      const now = event.timeStamp;
      const state = typeahead.current;
      const key = lower(event.key);
      state.text = now - state.at > TYPEAHEAD_RESET_MS ? key : state.text + key;
      state.at = now;
      // Repeating one letter cycles through matches; otherwise match the whole typed prefix.
      const repeated = [...state.text].every((char) => char === key);
      const match = findByText(index, repeated ? key : state.text);
      if (match >= 0) focusOption(match);
    }
  };

  const onListClick = (event: MouseEvent<HTMLDivElement>) => {
    const element = (event.target as HTMLElement).closest<HTMLElement>('[role="option"]');
    const index = element ? optionRefs.current.indexOf(element as HTMLDivElement) : -1;
    if (index >= 0) choose(index);
  };

  return (
    <div ref={anchorRef} className={cn('popover-anchor', className)}>
      <span id={labelId} className="sr-only">
        {label}
      </span>
      <button
        ref={triggerRef}
        type="button"
        className="select-trigger"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listId}
        aria-labelledby={`${labelId} ${valueId}`}
        aria-disabled={disabled || undefined}
        onClick={onTriggerClick}
        onKeyDown={onTriggerKeyDown}
      >
        {selected?.leading}
        <span id={valueId} className={cn(compact && 'sr-only')}>
          {selected?.label ?? ''}
        </span>
        <Icon icon={ChevronDown} size={16} className="select-chevron" />
      </button>
      {mounted && (
        <div
          ref={popoverRef}
          id={listId}
          role="listbox"
          tabIndex={-1}
          aria-labelledby={labelId}
          data-state={open ? 'open' : 'closed'}
          className="popover scroll"
          onKeyDown={onListKeyDown}
          onClick={onListClick}
        >
          {options.length === 0 && <p className="option-empty">{t('common.selectEmpty')}</p>}
          {options.map((option, index) => (
            <Fragment key={option.value}>
              <div
                ref={(element) => {
                  optionRefs.current[index] = element;
                }}
                id={`${listId}-${index}`}
                role="option"
                tabIndex={-1}
                aria-selected={option.value === value}
                className="option"
              >
                {option.leading}
                <span className="option-label">{option.label}</span>
                {option.count !== undefined && (
                  <>
                    <span className="option-count" aria-hidden="true">
                      {option.count}
                    </span>
                    <span className="sr-only">, {formatCount(option.count)}</span>
                  </>
                )}
                <span className="option-check">
                  {option.value === value && <Icon icon={Check} size={16} />}
                </span>
              </div>
              {option.separatorAfter && <div role="presentation" className="option-separator" />}
            </Fragment>
          ))}
        </div>
      )}
      <span className="sr-only" aria-live="polite">
        {announcement}
      </span>
    </div>
  );
}
