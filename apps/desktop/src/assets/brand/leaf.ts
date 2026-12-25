/**
 * Klauvie's mark: four plump leaves around an open centre. One leaf fills the top-left quadrant
 * with its inner corner at 0,0; the others are turns of it. `scripts/app-icons.mjs` draws the
 * app icon from the same leaf.
 */
export const LEAF =
  'M0 -10.5C0 -4 -4 0 -10.5 0C-16.6 0 -20.9 -2.8 -20.9 -7.5C-20.9 -11.3 -18 -14 -14.3 -14.3C-14 -18 -11.3 -20.9 -7.5 -20.9C-2.8 -20.9 0 -16.6 0 -10.5Z';
export const TURNS = [0, 90, 180, 270];
/** How far each leaf keeps from the centre lines, on a mark 48 units wide. */
export const LEAF_GAP = 1.15;
