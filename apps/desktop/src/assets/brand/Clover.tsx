import { LEAF, LEAF_GAP, TURNS } from './leaf';

/** Klauvie's four-leaf mark. Draws in `currentColor`; decorative. */
export function Clover({ size = 28, className }: { size?: number; className?: string }) {
  return (
    <svg
      viewBox="-24 -24 48 48"
      width={size}
      height={size}
      fill="currentColor"
      aria-hidden="true"
      focusable="false"
      className={className}
    >
      {TURNS.map((turn) => (
        <path
          key={turn}
          d={LEAF}
          transform={`rotate(${turn}) translate(-${LEAF_GAP} -${LEAF_GAP})`}
        />
      ))}
    </svg>
  );
}
