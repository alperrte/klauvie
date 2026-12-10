export interface SkeletonListProps {
  count?: number;
  label: string;
}

/** Card skeletons while data loads. The pulse stops under reduced motion. */
export function SkeletonList({ count = 3, label }: SkeletonListProps) {
  return (
    <div role="status" aria-busy="true" className="skeleton-list">
      <span className="sr-only">{label}</span>
      {Array.from({ length: count }, (_, index) => (
        <div key={index} className="skeleton-card" aria-hidden="true">
          <span className="skeleton-mark" />
          <span className="skeleton-lines">
            <span className="skeleton-bar skeleton-bar-wide" />
            <span className="skeleton-bar" />
          </span>
        </div>
      ))}
    </div>
  );
}
