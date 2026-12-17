// Easter eggs on the app's VieRenderer (KL-014G §6), ported from the KL-014E lab player onto the
// renderer's public egg surface (step hooks, extra objects, extra clips).
//
// - Companion and effect GLBs (cat, dog, bird, heart, star) load only when their egg starts and
//   are freed when it ends or is cut; their bytes are not kept.
// - Vie's clip and the companion's animation share one timeline: every frame the companion is
//   put on Vie's clip time, so they cannot drift apart.
// - Any other clip started on Vie (anything of higher priority) cuts the egg at once.
// - Reduced motion: eggs never start (the caller checks; `play` refuses as well).
import { AnimationMixer, LoopOnce, type AnimationAction, type Material, type Mesh } from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';

import catUrl from '../assets/vie/CP_Cat.glb?url';
import dogUrl from '../assets/vie/CP_Dog.glb?url';
import birdUrl from '../assets/vie/CP_Bird.glb?url';
import heartUrl from '../assets/vie/FX_Heart.glb?url';
import starsUrl from '../assets/vie/FX_Stars.glb?url';
import vieData from './vieData.json';
import {
  disposeMaterial,
  fetchBuffer,
  forgetBuffer,
  type Object3D,
  type VieRenderer,
} from './VieRenderer';

const FILES: Record<string, string> = {
  'CP_Cat.glb': catUrl,
  'CP_Dog.glb': dogUrl,
  'CP_Bird.glb': birdUrl,
  'FX_Heart.glb': heartUrl,
  'FX_Stars.glb': starsUrl,
};

export interface EggAsset {
  file: string;
  role: string;
  node?: string;
  animation?: string;
}
export interface EggEffect {
  /** Per frame [x, y, z, scale, spinDeg] in Blender axes (Vie's root space). */
  track?: number[][];
  /** Per frame opacity 0..1. */
  opacity?: number[];
}
/** A box in Vie's plane, metres (Blender x right, z up), Vie's root at the origin. */
export interface EggBox {
  x: [number, number];
  z: [number, number];
}
export interface EggSpec {
  frames: number;
  start: string;
  assets: EggAsset[];
  effects: Record<string, EggEffect>;
  box: EggBox;
  companion?: EggBox;
  vieOpacity?: number[];
}

export const EGGS = vieData.eggs as unknown as Record<string, EggSpec>;
export const FPS: number = vieData.fps;

export type EggEnd = 'ended' | 'interrupted' | 'cancelled' | 'failed';

interface Extra {
  object: Object3D;
  root: Object3D;
  mixer: AnimationMixer | null;
  action: AnimationAction | null;
  track: number[][] | null;
  opacity: number[] | null;
  materials: Material[];
}

interface Saved {
  opacity: number;
  transparent: boolean;
  depthWrite: boolean;
  forceSinglePass: boolean;
}

export interface EggPlay {
  /** Clip to play on Vie; defaults to the egg's own (E03 passes its aimed copy). */
  clip?: string;
  fade?: number;
  /** Plays the egg mirrored left-right (Vie and companion), on the side that has room. */
  mirror?: boolean;
  onEnd?: (why: EggEnd) => void;
}

export class EggStage {
  /** Files loaded so far (tests and measurements: animals load only on demand). */
  readonly loads: string[] = [];
  private name: string | null = null;
  private clip = '';
  private spec: EggSpec | null = null;
  private extras: Extra[] = [];
  private vieOpacity: number[] | null = null;
  private vieMats: Material[] = [];
  private readonly saved = new Map<Material, Saved>();
  private token = 0;
  private unhook: (() => void) | null = null;
  private onEnd: ((why: EggEnd) => void) | null = null;
  private ownClip = false;

  constructor(private readonly vie: VieRenderer) {}

  get playing(): string | null {
    return this.name;
  }

  /**
   * Loads what the egg needs, then starts Vie and its companion on the same frame. Resolves
   * false when the egg could not start (cancelled meanwhile, or an asset failed).
   */
  async play(name: string, opts: EggPlay = {}): Promise<boolean> {
    this.stop('interrupted');
    const spec = EGGS[name];
    if (!spec) return false;
    const token = ++this.token;
    let loaded: Extra[];
    try {
      loaded = await Promise.all(spec.assets.map((a) => this.load(name, spec, a)));
    } catch {
      opts.onEnd?.('failed');
      return false;
    }
    if (token !== this.token) {
      for (const x of loaded) free(x);
      opts.onEnd?.('cancelled');
      return false;
    }
    const clip = opts.clip ?? name;
    if (!this.vie.hasClip(clip)) {
      for (const x of loaded) free(x);
      opts.onEnd?.('failed');
      return false;
    }
    this.name = name;
    this.clip = clip;
    this.ownClip = clip !== name;
    this.spec = spec;
    this.extras = loaded;
    this.onEnd = opts.onEnd ?? null;
    for (const x of loaded) {
      if (x.opacity) this.prepare(x.materials);
      this.vie.addObject(x.object);
    }
    this.vieOpacity = spec.vieOpacity ?? null;
    if (this.vieOpacity) {
      this.vieMats = this.vie.materials();
      this.prepare(this.vieMats);
    }
    this.vie.setMirrored(opts.mirror === true);
    this.vie.play(clip, { fade: opts.fade ?? 0 });
    this.unhook = this.vie.addStepHook(this.step);
    this.step();
    return true;
  }

  /** Cuts the egg now (companion and effects go at once). Vie's next clip is the caller's. */
  stop(why: EggEnd = 'interrupted'): void {
    this.token += 1;
    if (this.name) this.cleanup(why);
  }

  dispose(): void {
    this.stop('cancelled');
  }

  // ---------------------------------------------------------------- internals

  private readonly step = (): boolean => {
    const spec = this.spec;
    if (!spec) return false;
    if (this.vie.currentClip !== this.clip) {
      this.cleanup('interrupted'); // something of higher priority took over Vie
      return false;
    }
    const t = this.vie.currentTime;
    const f = t * FPS;
    for (const x of this.extras) {
      if (x.action && x.mixer) {
        x.action.time = Math.min(t, x.action.getClip().duration);
        x.mixer.update(0);
      }
      if (x.track) applyTrack(x.object, x.track, f);
      if (x.opacity) this.fade(x.materials, sample(x.opacity, f));
    }
    if (this.vieOpacity) this.fade(this.vieMats, sample(this.vieOpacity, f));
    const clip = this.vie.getClip(this.clip);
    if (!this.vie.isPlaying && clip && t >= clip.duration - 1e-4) {
      this.cleanup('ended');
      return false;
    }
    return true;
  };

  private cleanup(why: EggEnd): void {
    this.unhook?.();
    this.unhook = null;
    for (const x of this.extras) {
      this.vie.removeObject(x.object);
      free(x);
    }
    this.extras = [];
    for (const [m, s] of this.saved) {
      m.opacity = s.opacity;
      m.transparent = s.transparent;
      m.depthWrite = s.depthWrite;
      m.forceSinglePass = s.forceSinglePass;
      m.needsUpdate = true;
    }
    this.saved.clear();
    this.vie.setMirrored(false);
    this.vieOpacity = null;
    this.vieMats = [];
    // A clip built for this run (E03 aimed at the cursor) leaves with it.
    if (this.ownClip && why !== 'interrupted') this.vie.unregisterClip(this.clip);
    else if (this.ownClip) queueMicrotask(() => this.dropOwnClip(this.clip));
    this.name = null;
    this.spec = null;
    this.ownClip = false;
    const onEnd = this.onEnd;
    this.onEnd = null;
    this.vie.requestFrame();
    onEnd?.(why);
  }

  /** After a cut, the aimed clip may still be fading out: drop it once it no longer plays. */
  private dropOwnClip(name: string): void {
    if (this.vie.currentClip !== name) this.vie.unregisterClip(name);
  }

  private async load(egg: string, spec: EggSpec, asset: EggAsset): Promise<Extra> {
    const url = FILES[asset.file];
    if (!url) throw new Error(`egg ${egg}: no file ${asset.file}`);
    this.loads.push(asset.file);
    let gltf;
    try {
      gltf = await new GLTFLoader().parseAsync(await fetchBuffer(url), '');
    } finally {
      forgetBuffer(url); // animals are not kept in memory between eggs
    }
    const effect = spec.effects[asset.role];
    const x: Extra = {
      object: gltf.scene,
      root: gltf.scene,
      mixer: null,
      action: null,
      track: null,
      opacity: effect?.opacity ?? null,
      materials: [],
    };
    const clip = asset.animation
      ? gltf.animations.find((c) => c.name === asset.animation)
      : undefined;
    if (clip) {
      x.mixer = new AnimationMixer(gltf.scene);
      x.action = x.mixer.clipAction(clip);
      x.action.setLoop(LoopOnce, 1);
      x.action.clampWhenFinished = true;
      x.action.play();
      x.action.paused = true; // driven by Vie's clip time in step()
    } else if (asset.node && effect?.track) {
      // E08 reuses one A03 star: its mesh and materials, moved by the manifest's track.
      const node = gltf.scene.getObjectByName(asset.node);
      if (!node) throw new Error(`egg ${egg}: no node ${asset.node}`);
      x.object = node.clone();
      x.object.rotation.set(0, 0, 0);
      x.track = effect.track;
    } else {
      throw new Error(`egg ${egg}: nothing drives ${asset.file}`);
    }
    x.object.traverse((o) => {
      const mesh = o as Mesh;
      if (!mesh.isMesh) return;
      mesh.frustumCulled = false;
      for (const m of Array.isArray(mesh.material) ? mesh.material : [mesh.material]) {
        if (!x.materials.includes(m)) x.materials.push(m);
      }
    });
    return x;
  }

  /** Blended for the whole egg, so the fade itself never switches shader programs. */
  private prepare(materials: Material[]): void {
    for (const m of materials) {
      if (this.saved.has(m)) continue;
      this.saved.set(m, {
        opacity: m.opacity,
        transparent: m.transparent,
        depthWrite: m.depthWrite,
        forceSinglePass: m.forceSinglePass,
      });
      m.transparent = true;
      m.forceSinglePass = true; // double-sided + blended would draw back faces through the front
      m.needsUpdate = true;
    }
  }

  private fade(materials: Material[], k: number): void {
    for (const m of materials) {
      const s = this.saved.get(m);
      if (!s) continue;
      m.opacity = s.opacity * k;
      m.depthWrite = k >= 0.999 ? s.depthWrite : false;
    }
  }
}

export function sample(values: readonly number[], f: number): number {
  if (values.length === 0) return 0;
  const i = Math.max(0, Math.min(values.length - 1, Math.floor(f)));
  const j = Math.min(values.length - 1, i + 1);
  const u = Math.max(0, Math.min(1, f - i));
  return values[i]! + (values[j]! - values[i]!) * u;
}

/** Track row [x, y, z, scale, spinDeg] in Blender axes -> three (x, z, -y). */
function applyTrack(object: Object3D, track: number[][], f: number): void {
  const col = (k: number) =>
    sample(
      track.map((r) => r[k] ?? 0),
      f,
    );
  const s = Math.max(0, col(3));
  object.position.set(col(0), col(2), -col(1));
  object.scale.setScalar(Math.max(s, 1e-4));
  object.visible = s > 1e-3;
  object.rotation.set(0, 0, -(col(4) * Math.PI) / 180);
}

function free(x: Extra): void {
  x.mixer?.stopAllAction();
  x.mixer?.uncacheRoot(x.root);
  const seen = new Set<Material>();
  for (const root of x.object === x.root ? [x.root] : [x.object, x.root]) {
    root.traverse((o) => {
      const mesh = o as Mesh;
      mesh.geometry?.dispose();
      const mats = Array.isArray(mesh.material)
        ? mesh.material
        : mesh.material
          ? [mesh.material]
          : [];
      for (const m of mats) {
        if (seen.has(m)) continue;
        seen.add(m);
        disposeMaterial(m);
      }
    });
  }
}
