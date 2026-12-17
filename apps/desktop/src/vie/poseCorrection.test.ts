import { Quaternion, Vector3 } from 'three';
import { describe, expect, it } from 'vitest';

import {
  HAPPY_SNAP_CLIPS,
  PAW_TWIST_KEEP_DEG,
  limitPawTwist,
  snapHappy,
  twistDegrees,
} from './poseCorrection';

// The left paw's rest rotation in the V5 GLB.
const REST = new Quaternion(-0.0367493, -0.0367493, -0.0564281, 0.9970531).normalize();
const Y = new Vector3(0, 1, 0);
const X = new Vector3(1, 0, 0);

/** rest · swing(about X) · twist(about Y), angles in degrees. */
function pose(twistDeg: number, swingDeg = 0): Quaternion {
  const swing = new Quaternion().setFromAxisAngle(X, (swingDeg * Math.PI) / 180);
  const twist = new Quaternion().setFromAxisAngle(Y, (twistDeg * Math.PI) / 180);
  return REST.clone().multiply(swing).multiply(twist);
}

function swingOf(rotation: Quaternion): Vector3 {
  // The bone's own Y axis after the pose: independent of the twist about it.
  return Y.clone().applyQuaternion(REST.clone().invert().multiply(rotation));
}

describe('paw twist corrective', () => {
  it('leaves the twists the clips use on purpose untouched', () => {
    for (const degrees of [0, 22, -44, 87, -96, PAW_TWIST_KEEP_DEG]) {
      const rotation = pose(degrees, 30);
      const before = rotation.clone();
      expect(limitPawTwist(REST, rotation)).toBe(false);
      expect(rotation.equals(before)).toBe(true);
    }
  });

  it('unwinds the A02 half turn and keeps where the paw points', () => {
    for (const degrees of [180, -180, 179, -179]) {
      const rotation = pose(degrees, 26);
      const direction = swingOf(rotation);
      expect(limitPawTwist(REST, rotation)).toBe(true);
      expect(Math.abs(twistDegrees(REST, rotation))).toBeLessThan(2);
      expect(swingOf(rotation).distanceTo(direction)).toBeLessThan(1e-6);
    }
  });

  it('tapers continuously between the kept twist and the half turn', () => {
    let previous = PAW_TWIST_KEEP_DEG;
    for (let degrees = PAW_TWIST_KEEP_DEG + 5; degrees <= 180; degrees += 5) {
      const rotation = pose(degrees);
      limitPawTwist(REST, rotation);
      const kept = twistDegrees(REST, rotation);
      expect(kept).toBeGreaterThanOrEqual(0);
      expect(kept).toBeLessThan(previous + 1e-6);
      expect(previous - kept).toBeLessThan(10); // no jump
      previous = kept;
    }
    // Both signs of the same large twist land on mirror values, so a sign flip cannot jump.
    const plus = pose(150);
    const minus = pose(-150);
    limitPawTwist(REST, plus);
    limitPawTwist(REST, minus);
    expect(twistDegrees(REST, plus)).toBeCloseTo(-twistDegrees(REST, minus), 6);
  });

  it('is idempotent, so a held pose is never corrected twice', () => {
    const rotation = pose(170, 40);
    limitPawTwist(REST, rotation);
    const once = rotation.clone();
    expect(limitPawTwist(REST, rotation)).toBe(false);
    expect(rotation.equals(once)).toBe(true);
  });
});

describe('snapHappy (E10 tickle eyes)', () => {
  it('keeps closed and fully happy eyes as they are', () => {
    expect(snapHappy(0)).toBe(0);
    expect(snapHappy(1)).toBe(1);
    expect(snapHappy(0.2)).toBe(0);
    expect(snapHappy(0.8)).toBe(1);
  });

  it('rises monotonically and passes the middle only briefly', () => {
    let previous = 0;
    for (let w = 0; w <= 1.0001; w += 0.05) {
      const value = snapHappy(w);
      expect(value).toBeGreaterThanOrEqual(previous - 1e-12);
      previous = value;
    }
    // The E10 taper samples that rendered dull, half shut eyes (0.84 and 0.15) leave the middle.
    expect(snapHappy(0.84)).toBe(1);
    expect(snapHappy(0.15)).toBe(0);
    expect(snapHappy(0.5)).toBeCloseTo(0.5, 6);
  });

  it('applies to the tickle only; clips with a deliberate soft squint keep theirs', () => {
    expect(HAPPY_SNAP_CLIPS.has('E10_Tickle')).toBe(true);
    for (const clip of ['E07_GhostTrick', 'E09_ClickWave', 'I02_ReleaseRebound', 'I03_HeadPat'])
      expect(HAPPY_SNAP_CLIPS.has(clip)).toBe(false);
  });
});
