// E03 CuriousCursor aimed at the real cursor (KL-014G §6), without the planning stall.
//
// The host hands over one pointer position from its own window: no global mouse or keyboard hook
// and nothing outside the app. The authored clip looks and flies up and to the right; only its
// directional channels change (root location and rotation, eye look morphs): mirrored for a cursor
// on the left, scaled by the cursor's height, clamped to the safe band, and the flight shortened
// until Vie's silhouette keeps the clearance from the cursor. A cursor already inside the
// clearance means the egg does not play.
//
// Cost: the silhouette is sampled once per renderer (about 66 poses, a vertex subset), the plan
// runs in a worker, and the aimed clip is built once. A newer request makes older answers stale.
import {
  AnimationClip,
  Matrix4,
  Quaternion,
  Vector3,
  type Bone,
  type Interpolant,
  type KeyframeTrack,
  type Mesh,
} from 'three';

import {
  convexHull,
  planCurious,
  type CuriousRequest,
  type CuriousResult,
  type CuriousShape,
  type Point,
} from './curiousPlan';
import vieData from './vieData.json';
import type { VieRenderer } from './VieRenderer';

export const CURIOUS_BASE = 'E03_CuriousCursor';
export const CURIOUS_AIMED = `${CURIOUS_BASE}@cursor`;
const NOMINAL: Point = { x: vieData.curious.nominal[0]!, y: vieData.curious.nominal[1]! };
const CENTER_Y = 0.48;
const BAND = { x: [-0.85, 0.85], y: [-0.35, 0.35] } as const; // manifest safe band (root offset)
const SAMPLE_EVERY = 2; // frames

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

type Plan = CuriousResult & { clip: string | null };

export class CuriousPlanner {
  private shape: CuriousShape | null = null;
  private worker: Worker | null = null;
  private nextId = 0;
  private waiting: { id: number; resolve: (r: CuriousResult | null) => void } | null = null;

  constructor(private readonly vie: VieRenderer) {}

  /**
   * Plans the flight toward `cursor` (Vie's plane, metres). Resolves with the aimed clip's name,
   * or null when the egg must not play or the request was replaced meanwhile.
   */
  async plan(cursor: Point): Promise<Plan | null> {
    const base = this.vie.getClip(CURIOUS_BASE);
    if (!base) return null;
    const shape = (this.shape ??= sampleShape(this.vie, base));
    const request: CuriousRequest = {
      shape,
      cursor,
      nominal: NOMINAL,
      centerY: CENTER_Y,
      band: BAND,
      clearance: vieData.curious.clearance,
      margin: 0.02,
    };
    const result = await this.run(request);
    if (!result) return null;
    if (result.amplitude === null) return { ...result, clip: null };
    this.vie.registerClip(retarget(this.vie, base, result, result.amplitude));
    return { ...result, clip: CURIOUS_AIMED };
  }

  /** Drops any pending answer (the egg is no longer wanted). */
  cancel(): void {
    this.nextId += 1;
    this.waiting?.resolve(null);
    this.waiting = null;
  }

  dispose(): void {
    this.cancel();
    this.worker?.terminate();
    this.worker = null;
    this.shape = null;
  }

  private run(request: CuriousRequest): Promise<CuriousResult | null> {
    this.cancel();
    const id = ++this.nextId;
    if (typeof Worker === 'undefined') {
      // Test environments without workers: same code, same answer, synchronous.
      return Promise.resolve(planCurious(request));
    }
    const worker = (this.worker ??= this.createWorker());
    return new Promise((resolve) => {
      this.waiting = { id, resolve };
      worker.postMessage({ id, request });
    });
  }

  private createWorker(): Worker {
    const worker = new Worker(new URL('./curious.worker.ts', import.meta.url), { type: 'module' });
    worker.onmessage = (event: MessageEvent<{ id: number; result: CuriousResult }>) => {
      const waiting = this.waiting;
      if (!waiting || waiting.id !== event.data.id) return; // stale: the cursor moved on
      this.waiting = null;
      waiting.resolve(event.data.result);
    };
    worker.onerror = () => {
      this.waiting?.resolve(null);
      this.waiting = null;
    };
    return worker;
  }
}

function rootBone(vie: VieRenderer): Bone {
  const bone = vie.model.getObjectByName('root') as Bone | undefined;
  if (!bone?.parent) throw new Error('Vie: no root bone');
  vie.model.updateMatrixWorld(true);
  return bone;
}

function sampleShape(vie: VieRenderer, base: AnimationClip): CuriousShape {
  const bone = rootBone(vie);
  const P = bone.parent!.matrixWorld.clone();
  const track = base.tracks.find((t) => t.name === `${bone.name}.position`);
  const frames = Math.round(base.duration * vieData.fps);
  const times: number[] = [];
  for (let f = 0; f <= frames; f += SAMPLE_EVERY) times.push(f / vieData.fps);
  const silhouettes = vie.sampleSilhouette(base, times);
  const interpolant = track
    ? (track as unknown as { createInterpolant(): Interpolant }).createInterpolant()
    : null;
  const rootAt = (t: number) =>
    interpolant
      ? new Vector3().fromArray(Array.from(interpolant.evaluate(t))).applyMatrix4(P)
      : bone.getWorldPosition(new Vector3());
  const w0 = rootAt(0);
  const offsets = new Float32Array(times.length * 3);
  const hulls = times.map((t, i) => {
    const w = rootAt(t);
    offsets[3 * i] = w.x - w0.x;
    offsets[3 * i + 1] = w.y - w0.y;
    offsets[3 * i + 2] = w.z - w0.z;
    const xy = silhouettes[i]!;
    const local = new Float32Array(xy.length);
    for (let k = 0; k < xy.length; k += 2) {
      local[k] = xy[k]! - w.x;
      local[k + 1] = xy[k + 1]! - w.y;
    }
    return convexHull(local);
  });
  return { hulls, offsets, origin: { x: w0.x, y: w0.y } };
}

/** The authored clip with its direction changed (the lab's KL-014E retarget, unchanged in effect). */
function retarget(
  vie: VieRenderer,
  base: AnimationClip,
  plan: CuriousResult,
  amp: number,
): AnimationClip {
  const { side, kx, ky, hx } = plan.aim;
  const bone = rootBone(vie);
  const P = bone.parent!.matrixWorld.clone();
  const Pinv = P.clone().invert();
  const qP = new Quaternion().setFromRotationMatrix(new Matrix4().extractRotation(P));
  const qPinv = qP.clone().invert();
  const eyes: { name: string; n: number; L: number; R: number; U: number; D: number }[] = [];
  vie.model.traverse((o) => {
    const dict = (o as Mesh).morphTargetDictionary;
    if (dict && dict['LookLeft'] !== undefined) {
      eyes.push({
        name: o.name,
        n: Object.keys(dict).length,
        L: dict['LookLeft'],
        R: dict['LookRight'] ?? -1,
        U: dict['LookUp'] ?? -1,
        D: dict['LookDown'] ?? -1,
      });
    }
  });

  const tracks: KeyframeTrack[] = base.tracks.map((track) => {
    if (track.name === `${bone.name}.position`) {
      const t = track.clone();
      const w0 = new Vector3().fromArray(t.values, 0).applyMatrix4(P);
      const w = new Vector3();
      for (let i = 0; i < t.values.length; i += 3) {
        w.fromArray(t.values, i).applyMatrix4(P).sub(w0);
        w.set(
          clamp(w.x * side * kx * amp, BAND.x[0], BAND.x[1]),
          clamp(w.y * ky * amp, BAND.y[0], BAND.y[1]),
          w.z * amp,
        );
        w.add(w0).applyMatrix4(Pinv).toArray(t.values, i);
      }
      return t;
    }
    if (track.name === `${bone.name}.quaternion` && side < 0) {
      // Mirror the turn about the x = 0 plane, relative to the first (rest) key.
      const t = track.clone();
      const q0w = qP.clone().multiply(new Quaternion().fromArray(t.values, 0));
      const q0wInv = q0w.clone().invert();
      const q = new Quaternion();
      for (let i = 0; i < t.values.length; i += 4) {
        const d = qP.clone().multiply(q.fromArray(t.values, i)).multiply(q0wInv);
        d.set(d.x, -d.y, -d.z, d.w);
        qPinv.clone().multiply(d).multiply(q0w).toArray(t.values, i);
      }
      return t;
    }
    const eye = eyes.find((e) => track.name === `${e.name}.morphTargetInfluences`);
    if (eye && eye.R >= 0 && eye.U >= 0 && eye.D >= 0) {
      const t = track.clone();
      const v = t.values;
      for (let i = 0; i < v.length; i += eye.n) {
        let l = v[i + eye.L]! * hx;
        let r = v[i + eye.R]! * hx;
        if (side < 0) [l, r] = [r, l];
        const up = v[i + eye.U]!;
        v[i + eye.L] = l;
        v[i + eye.R] = r;
        if (ky >= 0) v[i + eye.U] = up * clamp(ky, 0.3, 1);
        else {
          v[i + eye.U] = 0;
          v[i + eye.D] = Math.max(v[i + eye.D]!, up * clamp(-ky, 0.3, 1));
        }
      }
      return t;
    }
    return track;
  });
  return new AnimationClip(CURIOUS_AIMED, base.duration, tracks);
}
