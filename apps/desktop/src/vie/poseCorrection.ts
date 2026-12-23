// Runtime pose corrective (KL-014G.1 §7). The V5 model and its clips stay as exported; this only
// tames one artefact the skin cannot show well.
//
// In A02_NotificationPull (In, Hold and Out) the left paw bone turns 180° about its own axis
// (a "twist"). The skin between the shoulder and the paw cannot follow a half turn: it pinches
// into a thin neck with the paw as a ball at its end. Other clips twist a paw by up to about 96°
// (E01 Heart, E08 StarPlay) and look right, so those stay untouched.
//
// The rule, per paw bone, each frame after the mixer: split the rotation (relative to the bone's
// rest rotation) into a swing and a twist about the bone's own Y axis. A twist up to KEEP stays as
// it is; above KEEP it falls linearly to zero at 180°. The mapping is continuous, and it maps both
// +180° and −180° to zero, so a twist that flips sign at the half turn cannot make the paw jump.
// Applying it twice changes nothing.
import { Quaternion } from 'three';

/** Twist (degrees) a paw keeps unchanged. Above it the twist tapers to zero at 180°. */
export const PAW_TWIST_KEEP_DEG = 100;

/** The paw bones the corrective applies to (three.js sanitises "DEF-paw.L" to "DEF-pawL"). */
export const PAW_BONES = ['DEF-pawL', 'DEF-pawR'] as const;

const relative = new Quaternion();
const twist = new Quaternion();
const swing = new Quaternion();

/** Signed twist about local Y of `rotation` relative to `rest`, in degrees (−180, 180]. */
export function twistDegrees(rest: Quaternion, rotation: Quaternion): number {
  relative.copy(rest).invert().multiply(rotation);
  const degrees = (2 * Math.atan2(relative.y, relative.w) * 180) / Math.PI;
  return ((((degrees + 180) % 360) + 360) % 360) - 180;
}

/**
 * Writes the corrected rotation into `rotation` (in place). Returns true when it changed it.
 * `rest` is the bone's rest rotation in its parent's space.
 */
export function limitPawTwist(
  rest: Quaternion,
  rotation: Quaternion,
  keepDeg = PAW_TWIST_KEEP_DEG,
): boolean {
  const degrees = twistDegrees(rest, rotation); // also leaves `relative` = rest⁻¹ · rotation
  const size = Math.abs(degrees);
  if (size <= keepDeg) return false;
  const length = Math.hypot(relative.y, relative.w);
  if (length < 1e-9) return false; // a pure 180° swing has no defined twist
  twist.set(0, relative.y / length, 0, relative.w / length);
  swing.copy(relative).multiply(twist.invert());
  const kept = ((Math.sign(degrees) * keepDeg * (180 - size)) / (180 - keepDeg) / 180) * Math.PI;
  twist.set(0, Math.sin(kept / 2), 0, Math.cos(kept / 2));
  rotation.copy(rest).multiply(swing).multiply(twist);
  return true;
}

// E10 Tickle (KL-014G.1 §4): the happy "^ ^" eyes fade back to open eyes over about 0.8 s. A
// partly closed Happy shape has no eye highlight and reads as a dark, half shut dome, so the
// tickle ended on odd, dull eyes. In the clips listed here the Happy weight is pushed towards 0 or
// 1, which keeps the happy eyes longer and opens them in a short, blink-like moment. Other clips
// use a partial Happy on purpose (a soft squint), so they are not listed.

/** Clips whose Happy eye weight is snapped. */
export const HAPPY_SNAP_CLIPS: ReadonlySet<string> = new Set(['E10_Tickle']);

const SNAP_FROM = 0.35;
const SNAP_TO = 0.65;

/** Maps a Happy weight (0..1) so that little time is spent between closed and open. */
export function snapHappy(weight: number): number {
  const t = Math.min(1, Math.max(0, (weight - SNAP_FROM) / (SNAP_TO - SNAP_FROM)));
  return t * t * (3 - 2 * t);
}
