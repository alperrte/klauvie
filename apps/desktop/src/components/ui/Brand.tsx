import { Clover } from '../../assets/provisional';
import { cn } from '../../lib/cn';

export interface BrandMarkProps {
  /** Hide the word mark (narrow 64 px rail). The name stays available to assistive tech. */
  compact?: boolean;
  className?: string;
}

/** Clover + "klauvie" in Vie lavender (UI_DESIGN §2.4, BRAND_IDENTITY §4.1). */
export function BrandMark({ compact = false, className }: BrandMarkProps) {
  return (
    <div className={cn('brand', className)}>
      <Clover size={28} />
      {compact ? <span className="sr-only">klauvie</span> : <span>klauvie</span>}
    </div>
  );
}
