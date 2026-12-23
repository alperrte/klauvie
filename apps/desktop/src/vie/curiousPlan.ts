// E03 CuriousCursor planning as pure math (no Three.js, no DOM), so it runs in a worker and in
// unit tests alike. KL-014E measured the lab planner at 1–4.5 s on the main thread: it posed the
// whole skinned mesh many times. Here the silhouette is sampled once per model (convex hull per
// frame, relative to the root), and each plan only moves those hulls by the aimed root offset.
//
// The hull contains the silhouette, so a distance measured to the hull is never larger than the
// real one: the clearance it reports is safe (never optimistic).

export interface Point {
  x: number;
  y: number;
}

export interface Band {
  x: readonly [number, number];
  y: readonly [number, number];
}

/** Silhouette data sampled once from the authored clip. */
export interface CuriousShape {
  /** Per sample: convex hull of Vie's silhouette relative to the root, x/y pairs (metres). */
  hulls: Float32Array[];
  /** Per sample: the authored root offset from its first key, world x/y/z (metres). */
  offsets: Float32Array;
  /** World x/y of the root at the first key. */
  origin: Point;
}

export interface CuriousRequest {
  shape: CuriousShape;
  cursor: Point;
  nominal: Point;
  centerY: number;
  band: Band;
  clearance: number;
  /** Extra margin for what the hull simplification cannot see (mirroring, eye morphs). */
  margin: number;
}

export interface Aim {
  side: 1 | -1;
  kx: number;
  ky: number;
  hx: number;
}

export interface CuriousResult {
  /** 0..1 flight length, or null: the cursor is already too close, the egg does not play. */
  amplitude: number | null;
  clearance: number;
  aim: Aim;
}

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

export function aimFor(cursor: Point, nominal: Point, centerY: number): Aim {
  const k = clamp(Math.abs(cursor.x) / nominal.x, 0, 1);
  return {
    side: cursor.x >= 0 ? 1 : -1,
    kx: k,
    ky: clamp((cursor.y - centerY) / (nominal.y - centerY), -1, 1),
    hx: clamp(Math.abs(cursor.x) / nominal.x, 0.25, 1),
  };
}

/** The aimed root offset (world x/y) for one sample: the same formula as the clip retarget. */
export function aimedOffset(
  offsets: Float32Array,
  i: number,
  aim: Aim,
  amp: number,
  band: Band,
): Point {
  return {
    x: clamp(offsets[3 * i]! * aim.side * aim.kx * amp, band.x[0], band.x[1]),
    y: clamp(offsets[3 * i + 1]! * aim.ky * amp, band.y[0], band.y[1]),
  };
}

/** Smallest distance over the clip from the cursor to Vie's (hull) silhouette at amplitude `amp`. */
export function clearanceAt(req: CuriousRequest, aim: Aim, amp: number): number {
  const { shape, cursor } = req;
  let best = Infinity;
  for (let i = 0; i < shape.hulls.length; i += 1) {
    const o = aimedOffset(shape.offsets, i, aim, amp, req.band);
    // Cursor in the root's frame for this sample; mirroring the pose = mirroring the cursor.
    const px = (cursor.x - shape.origin.x - o.x) * aim.side;
    const py = cursor.y - shape.origin.y - o.y;
    const d = pointPolygon(px, py, shape.hulls[i]!);
    if (d < best) best = d;
    if (best === 0) break;
  }
  return best;
}

/** Longest flight (binary search on the amplitude) that keeps the clearance on every sample. */
export function planCurious(req: CuriousRequest): CuriousResult {
  const aim = aimFor(req.cursor, req.nominal, req.centerY);
  const need = req.clearance + req.margin;
  const still = clearanceAt(req, aim, 0);
  if (still < need) return { amplitude: null, clearance: still, aim };
  if (clearanceAt(req, aim, 1) >= need)
    return { amplitude: 1, clearance: clearanceAt(req, aim, 1), aim };
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < 8; i += 1) {
    const mid = (lo + hi) / 2;
    if (clearanceAt(req, aim, mid) >= need) lo = mid;
    else hi = mid;
  }
  return { amplitude: lo, clearance: clearanceAt(req, aim, lo), aim };
}

/** Convex hull (monotone chain) of x/y pairs; counter-clockwise, no repeated last point. */
export function convexHull(xy: ArrayLike<number>): Float32Array {
  const n = Math.floor(xy.length / 2);
  const idx = Array.from({ length: n }, (_, i) => i).sort(
    (a, b) => xy[2 * a]! - xy[2 * b]! || xy[2 * a + 1]! - xy[2 * b + 1]!,
  );
  if (n < 3) return Float32Array.from(idx.flatMap((i) => [xy[2 * i]!, xy[2 * i + 1]!]));
  const cross = (o: number, a: number, b: number) =>
    (xy[2 * a]! - xy[2 * o]!) * (xy[2 * b + 1]! - xy[2 * o + 1]!) -
    (xy[2 * a + 1]! - xy[2 * o + 1]!) * (xy[2 * b]! - xy[2 * o]!);
  const lower: number[] = [];
  for (const p of idx) {
    while (lower.length >= 2 && cross(lower[lower.length - 2]!, lower[lower.length - 1]!, p) <= 0)
      lower.pop();
    lower.push(p);
  }
  const upper: number[] = [];
  for (let k = idx.length - 1; k >= 0; k -= 1) {
    const p = idx[k]!;
    while (upper.length >= 2 && cross(upper[upper.length - 2]!, upper[upper.length - 1]!, p) <= 0)
      upper.pop();
    upper.push(p);
  }
  const hull = [...lower.slice(0, -1), ...upper.slice(0, -1)];
  return Float32Array.from(hull.flatMap((i) => [xy[2 * i]!, xy[2 * i + 1]!]));
}

/** Distance from a point to a convex polygon (0 inside). */
export function pointPolygon(px: number, py: number, poly: Float32Array): number {
  const n = poly.length / 2;
  if (n === 0) return Infinity;
  if (n === 1) return Math.hypot(px - poly[0]!, py - poly[1]!);
  let inside = n >= 3;
  let best = Infinity;
  for (let i = 0; i < n; i += 1) {
    const ax = poly[2 * i]!;
    const ay = poly[2 * i + 1]!;
    const j = (i + 1) % n;
    const bx = poly[2 * j]!;
    const by = poly[2 * j + 1]!;
    if ((bx - ax) * (py - ay) - (by - ay) * (px - ax) < 0) inside = false;
    best = Math.min(best, segment(px, py, ax, ay, bx, by));
  }
  return inside ? 0 : best;
}

function segment(px: number, py: number, ax: number, ay: number, bx: number, by: number): number {
  const vx = bx - ax;
  const vy = by - ay;
  const len = vx * vx + vy * vy;
  const u = len > 0 ? clamp(((px - ax) * vx + (py - ay) * vy) / len, 0, 1) : 0;
  return Math.hypot(px - (ax + u * vx), py - (ay + u * vy));
}
