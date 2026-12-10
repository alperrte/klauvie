const LEAF =
  'M24 24C18 19 15.4 15.6 15.4 12.4A4.6 4.6 0 0 1 24 10.2A4.6 4.6 0 0 1 32.6 12.4C32.6 15.6 30 19 24 24Z';

/** Provisional four-leaf clover mark (D.4). Draws in `currentColor`; decorative. */
export function Clover({ size = 28, className }: { size?: number; className?: string }) {
  return (
    <svg
      viewBox="0 0 48 48"
      width={size}
      height={size}
      fill="currentColor"
      aria-hidden="true"
      focusable="false"
      className={className}
    >
      {[0, 90, 180, 270].map((angle) => (
        <path key={angle} d={LEAF} transform={`rotate(${45 + angle} 24 24) translate(0 -1)`} />
      ))}
    </svg>
  );
}
