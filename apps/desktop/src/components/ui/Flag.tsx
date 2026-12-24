import type { ReactNode } from 'react';

import type { Locale } from '../../i18n';

const FLAGS: Record<Locale, ReactNode> = {
  tr: (
    <>
      <path fill="#e30a17" d="M0 0h60v40H0z" />
      <circle cx="20" cy="20" r="10" fill="#fff" />
      <circle cx="22.5" cy="20" r="8" fill="#e30a17" />
      <path
        fill="#fff"
        d="M27.83 20l3.45-1.12v-3.64l2.14 2.94 3.46-1.12L34.74 20l2.14 2.94-3.46-1.12-2.14 2.94v-3.64z"
      />
    </>
  ),
  en: (
    <>
      <path fill="#012169" d="M0 0h60v40H0z" />
      <path stroke="#fff" strokeWidth="8" d="M0 0l60 40M60 0L0 40" />
      <path
        stroke="#c8102e"
        strokeWidth="2.67"
        d="M29.26 21.11l-33-22M29.26 18.89l33-22M30.74 21.11l-33 22M30.74 18.89l33 22"
      />
      <path stroke="#fff" strokeWidth="13.33" d="M30 0v40M0 20h60" />
      <path stroke="#c8102e" strokeWidth="8" d="M30 0v40M0 20h60" />
    </>
  ),
};

/** The flag beside a language's name. Drawn here, because Windows has no flag emoji. */
export function Flag({ locale }: { locale: Locale }) {
  return (
    <svg className="flag" viewBox="0 0 60 40" fill="none" aria-hidden="true" focusable="false">
      {FLAGS[locale]}
    </svg>
  );
}
