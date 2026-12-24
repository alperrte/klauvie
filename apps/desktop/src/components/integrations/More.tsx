import type { ReactNode } from 'react';
import { ChevronRight } from 'lucide-react';

import { Icon } from '../ui';

/** What a card keeps closed until it is asked for. */
export function More({ summary, children }: { summary: ReactNode; children: ReactNode }) {
  return (
    <details className="intg-more">
      <summary>
        <Icon icon={ChevronRight} size={16} className="disclosure-chevron" />
        {summary}
      </summary>
      {children}
    </details>
  );
}
