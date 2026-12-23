import { describe, expect, it } from 'vitest';
import { aimFor, convexHull, planCurious, pointPolygon, type CuriousShape } from './curiousPlan';

const square = convexHull([0, 0, 1, 0, 1, 1, 0, 1, 0.5, 0.5]);

describe('E03 planning math', () => {
  it('builds a convex hull without inner points', () => {
    expect(square.length).toBe(8);
    expect(Array.from(square)).not.toContain(0.5);
  });

  it('measures distance to a convex polygon (0 inside)', () => {
    expect(pointPolygon(0.5, 0.5, square)).toBe(0);
    expect(pointPolygon(2, 0.5, square)).toBeCloseTo(1);
    expect(pointPolygon(2, 2, square)).toBeCloseTo(Math.SQRT2);
  });

  it('mirrors for a cursor on the left', () => {
    expect(aimFor({ x: -0.4, y: 0.85 }, { x: 0.85, y: 0.85 }, 0.48).side).toBe(-1);
  });

  // Vie as a 0.4 m square around the root that flies 1 m right and 0.3 m up over the clip.
  const shape: CuriousShape = {
    hulls: Array.from({ length: 11 }, () => convexHull([-0.2, 0, 0.2, 0, 0.2, 0.4, -0.2, 0.4])),
    offsets: Float32Array.from(
      Array.from({ length: 11 }, (_, i) => [i / 10, (0.3 * i) / 10, 0]).flat(),
    ),
    origin: { x: 0, y: 0 },
  };
  const base = {
    shape,
    nominal: { x: 0.85, y: 0.85 },
    centerY: 0.48,
    band: { x: [-0.85, 0.85], y: [-0.35, 0.35] } as const,
    clearance: 0.18,
    margin: 0.02,
  };

  it('refuses when the cursor is already on Vie', () => {
    expect(planCurious({ ...base, cursor: { x: 0.1, y: 0.2 } }).amplitude).toBeNull();
  });

  it('shortens the flight to keep the clearance, and never comes closer than it', () => {
    const plan = planCurious({ ...base, cursor: { x: 0.85, y: 0.85 } });
    expect(plan.amplitude).not.toBeNull();
    expect(plan.amplitude!).toBeLessThan(1);
    expect(plan.amplitude!).toBeGreaterThan(0);
    expect(plan.clearance).toBeGreaterThanOrEqual(0.2);
  });

  it('flies the full way when the cursor is far', () => {
    const plan = planCurious({ ...base, cursor: { x: 3, y: 0.85 } });
    expect(plan.amplitude).toBe(1);
  });
});
