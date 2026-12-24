// Vie's 3D renderer: plain Three.js, no framework and no physics. It loads the Vie GLB, plays its
// baked clips with an AnimationMixer, and draws only on demand (see FrameLoop). It owns its canvas
// so the GPU context can be released and later recreated without touching the host page.
//
// The GLB has no Blender-only data: constraints and drivers were baked into joint TRS and morph
// weights at export, so everything here is plain glTF (skin, morph targets, animations).
//
// KL-014G adds what the app needs on top of the KL-012 player:
// - cross-faded clip changes with an end callback (no hard cuts between states);
// - a mouth layer driven by the voice envelope, on top of whatever the clip does;
// - a small public surface for Easter eggs (step hooks, extra objects, extra clips);
// - two camera framings: the desk stage (Vie at a fixed place in a larger canvas) and the
//   orthographic popup camera that lines Vie up with the HTML notification panel.
//
// KL-014G.1 adds a pose corrective after every mixer update (poseCorrection.ts): a paw that
// turns more than 100° about its own axis is eased back, so the skin never pinches.
import {
  AnimationMixer,
  Color,
  DirectionalLight,
  LoopOnce,
  LoopRepeat,
  OrthographicCamera,
  PMREMGenerator,
  PerspectiveCamera,
  Plane,
  type Quaternion,
  Raycaster,
  Scene,
  Vector2,
  Vector3,
  WebGLRenderer,
  type AnimationAction,
  type AnimationClip,
  type Camera,
  Group,
  type Interpolant,
  type Material,
  type Mesh,
  type Object3D,
  type SkinnedMesh,
  type Texture,
  type WebGLRenderTarget,
} from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';

import { FrameLoop } from './FrameLoop';
import { HAPPY_SNAP_CLIPS, PAW_BONES, limitPawTwist, snapHappy } from './poseCorrection';

export type VieView = 'front' | 'threequarter';

/** Thrown when no usable WebGL context exists. The host then shows the static fallback image. */
export class VieUnavailableError extends Error {
  constructor(message: string, options?: ErrorOptions) {
    super(message, options);
    this.name = 'VieUnavailableError';
  }
}

export interface VieGaze {
  /** -1 (Vie's eyes toward the viewer's left) to 1 (right). */
  x: number;
  /** -1 (down) to 1 (up). */
  y: number;
}

/** A point on Vie's plane (z = 0) in metres: x right, y up, Vie's root at the origin. */
export interface PlanePoint {
  x: number;
  y: number;
}

export interface VieRendererOptions {
  /** Element the canvas is placed in. Its size drives the canvas size. */
  container: HTMLElement;
  /** URL of the Vie GLB (a file served by the app itself). */
  modelUrl: string;
  view?: VieView;
  /** Frame cap while animating. Default 30. */
  maxFps?: number;
  /** Upper limit for the device pixel ratio. Default 2. */
  maxPixelRatio?: number;
  /**
   * Refuse a software renderer (it would burn CPU). Default true; the caller then shows the
   * static image instead. Tests in headless browsers turn this off.
   */
  refuseSoftwareGl?: boolean;
  onContextLost?: () => void;
  onContextRestored?: () => void;
  /**
   * Waits for the shaders before the first frame. On a computer that has not compiled them yet,
   * the first frame would otherwise hold the whole page while they compile.
   */
  compileFirst?: boolean;
}

export interface PlayOptions {
  loop?: boolean;
  /** Cross-fade from the current clip, in seconds. 0 cuts. Default 0. */
  fade?: number;
  /** Called once when a one-shot clip reaches its end (not when it is replaced or stopped). */
  onEnd?: () => void;
}

export interface PoseOptions {
  /** Clip time to hold, in seconds. Default 0 (the first frame). */
  at?: number;
  fade?: number;
}

/**
 * Desk framing: the canvas is a stage larger than Vie, and Vie's square (what a square canvas of
 * `size` px would show) sits at (`x`, `y`) CSS px from the canvas' top-left corner.
 */
export interface VieFraming {
  x: number;
  y: number;
  size: number;
}

/**
 * Metres of Vie's plane that fill the height of Vie's desk box: Vie (0.955 m) plus a little room
 * for the ears and the float, so the visible character fills about 88% of the box.
 */
export const DESK_FIT_M = 1.08;

/**
 * Desk framing for Vie's box (CSS px, relative to the stage's top-left corner): Vie's root stands
 * at the box's bottom centre and DESK_FIT_M metres fill its height. The front camera's square view
 * is then larger than the box; the stage shows whatever of it falls on the canvas.
 */
export function deskFraming(box: {
  x: number;
  y: number;
  width: number;
  height: number;
}): VieFraming {
  const view = VIEWS.front;
  const pxPerMetre = box.height / DESK_FIT_M;
  const squareMetres = 2 * view.dist * Math.tan((LENS_FOV * Math.PI) / 360);
  const size = squareMetres * pxPerMetre;
  const centreX = box.x + box.width / 2;
  const centreY = box.y + box.height - view.target * pxPerMetre;
  return {
    x: Math.round(centreX - size / 2),
    y: Math.round(centreY - size / 2),
    size: Math.round(size),
  };
}

/** Popup framing: an orthographic window onto Vie's plane, in metres (three.js axes). */
export interface VieOrthoFrame {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

/** Runs once per drawn frame after the clips advance. Return true to ask for another frame. */
export type StepHook = (delta: number, info: { wasPaused: boolean }) => boolean | void;

export interface VieStats {
  loadMs: number;
  parseMs: number;
  framesRendered: number;
  drawCalls: number;
  triangles: number;
  geometries: number;
  textures: number;
  programs: number;
  clips: number;
  contextAlive: boolean;
}

// Camera and light rig. The directions and strengths are those of the Blender review scene
// (design: vie_render.py "neutral" look), so the same pose can be compared image to image.
// Blender: sun strength S gives the same diffuse result as a Three.js directional light of
// intensity S; a uniform world of strength W gives a uniform environment of intensity W.
const VIEWS: Record<VieView, { az: number; el: number; dist: number; target: number }> = {
  front: { az: 0, el: 4, dist: 2.6, target: 0.49 },
  threequarter: { az: 40, el: 12, dist: 2.35, target: 0.47 },
};
const LENS_FOV = 2 * Math.atan(18 / 50) * (180 / Math.PI); // 50 mm lens, 36 mm sensor
const LIGHTS = [
  { az: -35, el: 45, intensity: 1.9, color: 0xfff6eb },
  { az: 60, el: 15, intensity: 0.45, color: 0xffffff },
  { az: 170, el: 30, intensity: 1.0, color: 0xffffff },
];
const ENV_COLOR = 0xf1edf7;
const ENV_INTENSITY = 0.66;

/** Direction from the subject to the viewer, Blender convention (az 0 = front) in Three's Y-up space. */
function direction(azDeg: number, elDeg: number): Vector3 {
  const a = (azDeg * Math.PI) / 180;
  const e = (elDeg * Math.PI) / 180;
  return new Vector3(Math.sin(a) * Math.cos(e), Math.sin(e), Math.cos(a) * Math.cos(e));
}

const LOOK_KEYS = ['LookLeft', 'LookRight', 'LookUp', 'LookDown'] as const;
/** Gaze easing: fraction of the remaining distance covered per second (exponential smoothing). */
const GAZE_RATE = 14;
const GAZE_SETTLE = 0.004;
/** Mouth layer on top of the clip, per unit of voice envelope (0..1). */
const MOUTH_OPEN = 0.9;
const MOUTH_ROUND = 0.3;
/** Depth lead of the mouth over the skin, in depth-buffer units: 2 to 8 mm in Vie's two cameras. */
const MOUTH_DEPTH_LEAD = -2000;

interface MorphMesh {
  mesh: Mesh;
  /** Morph weights the mesh had at load (the mixer's "original" value). */
  rest: number[];
  look: Record<(typeof LOOK_KEYS)[number], number> | null;
  mouth: { open: number; round: number; closed: number } | null;
  /** Index of the Happy eye shape, or -1. */
  happy: number;
}

export class VieRenderer {
  private canvas: HTMLCanvasElement | null = null;
  private renderer: WebGLRenderer | null = null;
  private envTarget: WebGLRenderTarget | null = null;
  private readonly scene = new Scene();
  /** Companions and effects: mirrored together with Vie when an egg plays on the other side. */
  private readonly extras = new Group();
  private readonly perspective: PerspectiveCamera;
  private ortho: OrthographicCamera | null = null;
  private framing: VieFraming | null = null;
  private readonly root: Group;
  private readonly mixer: AnimationMixer;
  private readonly clipList: AnimationClip[];
  private readonly morphMeshes: MorphMesh[];
  /** Paw bones and their rest rotations, for the pose corrective. */
  private readonly paws: { bone: Object3D; rest: Quaternion }[];
  private readonly loop: FrameLoop;
  private resizeObserver: ResizeObserver | null = null;
  private action: AnimationAction | null = null;
  /** The action being faded out; stopped as soon as it is no longer visible. */
  private fading: AnimationAction | null = null;
  private onEnd: { action: AnimationAction; run: () => void } | null = null;
  private endQueue: (() => void)[] = [];
  private interpolants = new Map<string, Interpolant>();
  private gazeTarget: VieGaze | null = null;
  private readonly gaze = { x: 0, y: 0 };
  private mouthSource: (() => number) | null = null;
  private readonly hooks = new Set<StepHook>();
  private hookWantsMore = false;
  private active = true;
  private disposed = false;
  private frames = 0;
  private readonly timing: { loadMs: number; parseMs: number };

  private constructor(
    private readonly opts: VieRendererOptions,
    gltfScene: Group,
    clips: AnimationClip[],
    timing: { loadMs: number; parseMs: number },
  ) {
    this.timing = timing;
    this.root = gltfScene;
    this.clipList = [...clips];
    this.mixer = new AnimationMixer(gltfScene);
    this.mixer.addEventListener('finished', this.onFinished);
    this.scene.add(gltfScene);
    this.scene.add(this.extras);

    const view = VIEWS[opts.view ?? 'front'];
    this.perspective = new PerspectiveCamera(LENS_FOV, 1, 0.1, 20);
    const target = new Vector3(0, view.target, 0);
    this.perspective.position.copy(target).addScaledVector(direction(view.az, view.el), view.dist);
    this.perspective.lookAt(target);

    for (const spec of LIGHTS) {
      const light = new DirectionalLight(spec.color, spec.intensity);
      light.position.copy(direction(spec.az, spec.el).multiplyScalar(5));
      this.scene.add(light);
    }

    this.morphMeshes = [];
    gltfScene.traverse((object) => {
      const mesh = object as Mesh;
      if (mesh.isMesh) {
        mesh.frustumCulled = false; // posed bounds differ from the rest bounds
        enableSoftEdges(mesh);
      }
      const dict = mesh.morphTargetDictionary;
      if (!dict || !mesh.morphTargetInfluences) return;
      let look: MorphMesh['look'] = null;
      if (dict['LookLeft'] !== undefined) {
        look = {} as NonNullable<MorphMesh['look']>;
        for (const key of LOOK_KEYS) look[key] = dict[key] ?? -1;
      }
      const mouth =
        dict['Open'] !== undefined
          ? { open: dict['Open'], round: dict['RoundO'] ?? -1, closed: dict['Closed'] ?? -1 }
          : null;
      if (!look && !mouth) return;
      if (mouth) keepMouthOnSkin(mesh);
      this.morphMeshes.push({
        mesh,
        rest: [...mesh.morphTargetInfluences],
        look,
        mouth,
        happy: dict['Happy'] ?? -1,
      });
    });

    // No clip has run yet, so each bone still holds its rest rotation from the GLB.
    this.paws = [];
    for (const name of PAW_BONES) {
      const bone = gltfScene.getObjectByName(name);
      if (bone) this.paws.push({ bone, rest: bone.quaternion.clone() });
    }

    this.loop = new FrameLoop((delta) => this.frame(delta), opts.maxFps ?? 30);
  }

  /** Loads and parses the GLB, then creates the GL context. Throws VieUnavailableError without WebGL. */
  static async create(opts: VieRendererOptions): Promise<VieRenderer> {
    const t0 = performance.now();
    const loader = new GLTFLoader();
    const buffer = await fetchBuffer(opts.modelUrl);
    const t1 = performance.now();
    const gltf = await loader.parseAsync(buffer, '');
    const t2 = performance.now();
    const vie = new VieRenderer(opts, gltf.scene, gltf.animations, {
      loadMs: t1 - t0,
      parseMs: t2 - t1,
    });
    try {
      if (opts.compileFirst) await vie.createCompiledContext();
      else vie.createContext();
    } catch (error) {
      vie.dispose();
      throw error;
    }
    return vie;
  }

  // ---------------------------------------------------------------- public controls

  /** The clips the model carries, plus any registered at runtime. */
  get clips(): readonly AnimationClip[] {
    return this.clipList;
  }

  hasClip(name: string): boolean {
    return this.clipList.some((c) => c.name === name);
  }

  getClip(name: string): AnimationClip | undefined {
    return this.clipList.find((c) => c.name === name);
  }

  /** Shows one frame of a clip as a still pose and stops drawing (0 FPS) once any fade is done. */
  showPose(clipName: string, opts: PoseOptions = {}): void {
    const clip = this.find(clipName);
    const action = this.start(clip, false, opts.fade ?? 0);
    action.time = Math.max(0, Math.min(opts.at ?? 0, clip.duration));
    action.paused = true;
    this.mixer.update(0);
    this.correctPose();
    this.invalidate();
  }

  /**
   * Plays a clip. A looping clip keeps drawing until something else plays; a one-shot holds its
   * last pose and calls `onEnd`. The boolean form is the KL-012 signature (`loop`).
   */
  play(clipName: string, opts: PlayOptions | boolean = {}): void {
    const o: PlayOptions = typeof opts === 'boolean' ? { loop: opts } : opts;
    const clip = this.find(clipName);
    const action = this.start(clip, o.loop ?? false, o.fade ?? 0);
    if (o.onEnd && !o.loop) this.onEnd = { action, run: o.onEnd };
    this.invalidate();
  }

  /**
   * Continues the current clip from where a still pose (`showPose`) stopped it, so a frozen hold
   * breathes again without jumping back to its first frame.
   */
  resume(loop: boolean): void {
    const action = this.action;
    if (!action) return;
    action.setLoop(loop ? LoopRepeat : LoopOnce, loop ? Infinity : 1);
    action.enabled = true;
    action.paused = false;
    if (!action.isScheduled()) action.play();
    this.invalidate();
  }

  /** Freezes the current pose; drawing stops after one more frame. */
  stop(): void {
    if (this.action) this.action.paused = true;
    this.onEnd = null;
    this.invalidate();
  }

  /** Playback speed of the current clip (the popup fast-forwards its entrance on hover). */
  setTimeScale(scale: number): void {
    if (this.action) this.action.timeScale = scale;
    this.invalidate();
  }

  get currentClip(): string | null {
    return this.action?.getClip().name ?? null;
  }

  /** Time in the current clip, in seconds. */
  get currentTime(): number {
    return this.action?.time ?? 0;
  }

  get isPlaying(): boolean {
    return this.action?.isRunning() ?? false;
  }

  /** Eye direction on top of the current expression. `null` returns control to the clip. */
  setGaze(gaze: VieGaze | null): void {
    this.gazeTarget = gaze ? { x: clamp(gaze.x), y: clamp(gaze.y) } : null;
    this.invalidate();
  }

  /**
   * Lip movement on top of the clip: `source` returns the current voice level 0..1 (read once per
   * frame). Frames keep coming while a source is set, so a voice that outlasts its clip still
   * moves the mouth on the held last pose. `null` hands the mouth back to the clip.
   */
  setMouthSource(source: (() => number) | null): void {
    this.mouthSource = source;
    this.invalidate();
  }

  /** False while the window is hidden: all drawing and animation stop. True resumes with one frame. */
  setActive(active: boolean): void {
    if (this.active === active || this.disposed) return;
    this.active = active;
    if (active) this.loop.resume();
    else this.loop.pause();
  }

  /** Frees the WebGL context and canvas. The parsed model stays in memory; `restoreGpu()` brings it back. */
  releaseGpu(): void {
    if (!this.renderer || this.disposed) return;
    this.loop.pause();
    this.destroyContext();
  }

  restoreGpu(): void {
    if (this.renderer || this.disposed) return;
    this.createContext();
    if (this.active) this.loop.resume();
  }

  get hasContext(): boolean {
    return this.renderer !== null;
  }

  // ---------------------------------------------------------------- framing and hit testing

  /** Desk stage framing (see VieFraming); `null` frames Vie to fill the canvas as before. */
  setFraming(framing: VieFraming | null): void {
    this.framing = framing;
    this.ortho = null;
    this.updateCamera();
    this.invalidate();
  }

  /** Popup framing: an orthographic camera looking at Vie's plane head-on. */
  setOrtho(frame: VieOrthoFrame): void {
    const camera = this.ortho ?? new OrthographicCamera();
    camera.left = frame.left;
    camera.right = frame.right;
    camera.top = frame.top;
    camera.bottom = frame.bottom;
    camera.near = 0.1;
    camera.far = 20;
    camera.position.set(0, 0, 5);
    camera.lookAt(0, 0, 0);
    camera.updateProjectionMatrix();
    this.ortho = camera;
    this.invalidate();
  }

  /** A pointer position in client pixels -> Vie's plane (z = 0), through the active camera. */
  clientToPlane(clientX: number, clientY: number): PlanePoint | null {
    const rect = this.canvas?.getBoundingClientRect();
    if (!rect || rect.width === 0 || rect.height === 0) return null;
    const ndc = new Vector2(
      ((clientX - rect.left) / rect.width) * 2 - 1,
      -((clientY - rect.top) / rect.height) * 2 + 1,
    );
    const ray = new Raycaster();
    ray.setFromCamera(ndc, this.camera);
    const hit = new Vector3();
    return ray.ray.intersectPlane(new Plane(new Vector3(0, 0, 1), 0), hit)
      ? { x: hit.x, y: hit.y }
      : null;
  }

  /** A point in Vie's space (three.js axes, metres) -> client pixels. */
  planeToClient(x: number, y: number, z = 0): PlanePoint | null {
    const rect = this.canvas?.getBoundingClientRect();
    if (!rect || rect.width === 0 || rect.height === 0) return null;
    this.camera.updateMatrixWorld();
    const p = new Vector3(x, y, z).project(this.camera);
    return {
      x: rect.left + ((p.x + 1) / 2) * rect.width,
      y: rect.top + ((1 - p.y) / 2) * rect.height,
    };
  }

  // ---------------------------------------------------------------- Easter egg surface

  /** Runs `hook` on every drawn frame, after the clips advance and before the draw. */
  addStepHook(hook: StepHook): () => void {
    this.hooks.add(hook);
    return () => {
      this.hooks.delete(hook);
    };
  }

  /** Adds an object (a companion, an effect) to Vie's scene, in Vie's root space. */
  addObject(object: Object3D): void {
    this.extras.add(object);
    this.invalidate();
  }

  removeObject(object: Object3D): void {
    this.extras.remove(object);
    this.invalidate();
  }

  /**
   * Mirrors Vie and its companions left-right, so an egg can play on the side that has room. The
   * lights stay where they are; three.js flips the face winding of mirrored meshes itself.
   */
  setMirrored(mirrored: boolean): void {
    const sx = mirrored ? -1 : 1;
    if (this.root.scale.x === sx) return;
    this.root.scale.x = sx;
    this.extras.scale.x = sx;
    this.invalidate();
  }

  get mirrored(): boolean {
    return this.root.scale.x < 0;
  }

  /** Vie's own materials (for whole-body fades). */
  materials(): Material[] {
    const out: Material[] = [];
    this.root.traverse((object) => {
      const mesh = object as Mesh;
      if (!mesh.isMesh) return;
      for (const m of Array.isArray(mesh.material) ? mesh.material : [mesh.material]) {
        if (!out.includes(m)) out.push(m);
      }
    });
    return out;
  }

  /** Vie's model root (the glTF scene). Hosts may offset or squash it; the clips animate its bones. */
  get model(): Object3D {
    return this.root;
  }

  /** Adds a clip built at runtime (E03 aimed at the cursor). A clip of the same name is replaced. */
  registerClip(clip: AnimationClip): void {
    this.unregisterClip(clip.name);
    this.clipList.push(clip);
  }

  unregisterClip(name: string): void {
    const index = this.clipList.findIndex((c) => c.name === name);
    if (index < 0) return;
    const clip = this.clipList[index]!;
    if (this.action?.getClip() === clip) this.showPose('REST');
    this.mixer.uncacheClip(clip);
    this.clipList.splice(index, 1);
    for (const key of [...this.interpolants.keys()]) {
      if (key.startsWith(`${clip.uuid}|`)) this.interpolants.delete(key);
    }
  }

  /** Asks for at least one more frame. */
  requestFrame(): void {
    this.invalidate();
  }

  /**
   * Evaluates `clip` at each of `times` on a private mixer and returns, per time, the x/y of a fixed
   * subset of skinned vertices (about `maxPoints`) in Vie's space. The visible pose is restored
   * before this returns, so nothing of it is ever drawn. Used to plan E03 off the main thread.
   */
  sampleSilhouette(clip: AnimationClip, times: number[], maxPoints = 512): Float32Array[] {
    const meshes: SkinnedMesh[] = [];
    let total = 0;
    this.root.traverse((object) => {
      const mesh = object as SkinnedMesh;
      if (mesh.isSkinnedMesh) {
        meshes.push(mesh);
        total += mesh.geometry.attributes.position!.count;
      }
    });
    const stride = Math.max(1, Math.floor(total / maxPoints));
    const saved = this.saveBones();
    const mixer = new AnimationMixer(this.root);
    const action = mixer.clipAction(clip);
    action.play();
    action.paused = true;
    const out: Float32Array[] = [];
    const tmp = new Vector3();
    try {
      for (const time of times) {
        action.time = Math.min(time, clip.duration);
        mixer.update(0);
        this.correctPose();
        this.root.updateMatrixWorld(true);
        const xy: number[] = [];
        let counter = 0;
        for (const mesh of meshes) {
          mesh.skeleton.update();
          const n = mesh.geometry.attributes.position!.count;
          for (let i = 0; i < n; i += 1, counter += 1) {
            if (counter % stride !== 0) continue;
            mesh.getVertexPosition(i, tmp).applyMatrix4(mesh.matrixWorld);
            xy.push(tmp.x, tmp.y);
          }
        }
        out.push(Float32Array.from(xy));
      }
    } finally {
      mixer.stopAllAction();
      mixer.uncacheRoot(this.root);
      this.restoreBones(saved);
    }
    return out;
  }

  // ---------------------------------------------------------------- measurement

  stats(): VieStats {
    const info = this.renderer?.info;
    return {
      loadMs: this.timing.loadMs,
      parseMs: this.timing.parseMs,
      framesRendered: this.frames,
      drawCalls: info?.render.calls ?? 0,
      triangles: info?.render.triangles ?? 0,
      geometries: info?.memory.geometries ?? 0,
      textures: info?.memory.textures ?? 0,
      programs: info?.programs?.length ?? 0,
      clips: this.clipList.length,
      contextAlive: this.renderer !== null && !this.renderer.getContext().isContextLost(),
    };
  }

  /** Measurement helper: renders `count` frames, waiting for the GPU each time, and returns the mean ms. */
  benchmark(count: number): number {
    const renderer = this.renderer;
    if (!renderer) return Number.NaN;
    const gl = renderer.getContext();
    const t0 = performance.now();
    for (let i = 0; i < count; i += 1) {
      renderer.render(this.scene, this.camera);
      gl.finish();
    }
    return (performance.now() - t0) / count;
  }

  /** Current frame as a PNG/WebP data URL (used for the comparison images and the fallback image). */
  snapshot(type = 'image/png', quality?: number): string {
    this.drawNow();
    return this.canvas?.toDataURL(type, quality) ?? '';
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    this.loop.dispose();
    this.hooks.clear();
    this.mouthSource = null;
    this.onEnd = null;
    this.endQueue = [];
    this.mixer.removeEventListener('finished', this.onFinished);
    this.mixer.stopAllAction();
    this.mixer.uncacheRoot(this.root);
    this.destroyContext();
    this.root.traverse((object) => {
      const mesh = object as SkinnedMesh;
      mesh.geometry?.dispose();
      mesh.skeleton?.dispose();
      const materials = Array.isArray(mesh.material)
        ? mesh.material
        : mesh.material
          ? [mesh.material]
          : [];
      for (const material of materials) disposeMaterial(material);
    });
    this.scene.clear();
    this.interpolants.clear();
  }

  // ---------------------------------------------------------------- internals

  private get camera(): Camera {
    return this.ortho ?? this.perspective;
  }

  private find(name: string): AnimationClip {
    const clip = this.clipList.find((c) => c.name === name);
    if (!clip) throw new Error(`Vie: no clip named "${name}"`);
    return clip;
  }

  private start(clip: AnimationClip, loop: boolean, fade: number): AnimationAction {
    const previous = this.action;
    const action = this.mixer.clipAction(clip);
    this.onEnd = null;
    // Only one fade at a time: whatever was still fading out goes now.
    if (this.fading && this.fading !== action && this.fading !== previous) this.fading.stop();
    this.fading = null;
    const crossFade = fade > 0 && previous !== null && previous !== action && previous.enabled;
    if (!crossFade) {
      this.mixer.stopAllAction();
    }
    action.reset();
    action.setLoop(loop ? LoopRepeat : LoopOnce, loop ? Infinity : 1);
    action.clampWhenFinished = true;
    action.timeScale = 1;
    action.play();
    if (crossFade && previous) {
      previous.crossFadeTo(action, fade, false);
      this.fading = previous;
    }
    this.action = action;
    return action;
  }

  private readonly onFinished = (event: { action?: AnimationAction }): void => {
    const pending = this.onEnd;
    if (pending && event.action === pending.action) {
      this.onEnd = null;
      this.endQueue.push(pending.run);
    }
  };

  private invalidate(): void {
    this.loop.request();
  }

  private isFading(): boolean {
    const fading = this.fading;
    if (!fading) return false;
    if (!fading.enabled || fading.getEffectiveWeight() <= 0) {
      fading.stop();
      this.fading = null;
      return false;
    }
    return true;
  }

  private isAnimating(): boolean {
    const running = this.action !== null && this.action.isRunning();
    const target = this.gazeTarget ?? { x: 0, y: 0 };
    const settling =
      Math.abs(target.x - this.gaze.x) > GAZE_SETTLE ||
      Math.abs(target.y - this.gaze.y) > GAZE_SETTLE;
    return (
      running || settling || this.isFading() || this.mouthSource !== null || this.hookWantsMore
    );
  }

  /** One frame of the loop: advance the mixer, run hooks, ease the gaze, draw. True while more is needed. */
  private frame(delta: number): boolean {
    const wasPaused = this.action?.paused ?? true;
    this.mixer.update(delta);
    this.correctPose();
    let more = false;
    for (const hook of [...this.hooks]) {
      // One failing hook (an egg, a drag) must not stop the loop for good: it is dropped.
      try {
        if (hook(delta, { wasPaused }) === true) more = true;
      } catch (error) {
        this.hooks.delete(hook);
        console.error('Vie: a step hook failed and was removed', error);
      }
    }
    this.hookWantsMore = more;
    const target = this.gazeTarget ?? { x: 0, y: 0 };
    const k = 1 - Math.exp(-GAZE_RATE * delta);
    this.gaze.x += (target.x - this.gaze.x) * k;
    this.gaze.y += (target.y - this.gaze.y) * k;
    if (Math.abs(target.x - this.gaze.x) <= GAZE_SETTLE) this.gaze.x = target.x;
    if (Math.abs(target.y - this.gaze.y) <= GAZE_SETTLE) this.gaze.y = target.y;
    this.drawNow();
    // End callbacks run after the frame, so they may start the next clip.
    const ended = this.endQueue;
    this.endQueue = [];
    for (const run of ended) {
      try {
        run();
      } catch (error) {
        console.error('Vie: a clip end callback failed', error);
      }
    }
    return this.isAnimating();
  }

  /**
   * Runs after every mixer update. The mixer writes a bone only when the clip value changes, so a
   * corrected bone keeps its corrected rotation until the clip moves it again; the corrective is
   * idempotent, so running it on an already corrected bone changes nothing.
   */
  private correctPose(): void {
    for (const paw of this.paws) limitPawTwist(paw.rest, paw.bone.quaternion);
  }

  private drawNow(): void {
    const renderer = this.renderer;
    if (!renderer || renderer.getContext().isContextLost()) return;
    this.applyMorphLayers();
    renderer.render(this.scene, this.camera);
    this.frames += 1;
  }

  /**
   * Eye and mouth weights = the clips' own values (blended by action weight, as the mixer does)
   * + the gaze + the voice. The clip value is read from the clip tracks, not from the mesh: the
   * mixer only writes a weight when the clip value changes, so a value this code had overwritten
   * would never be put back.
   */
  private applyMorphLayers(): void {
    const level = this.mouthSource ? Math.max(0, Math.min(1, this.mouthSource())) : 0;
    for (const entry of this.morphMeshes) {
      const influences = entry.mesh.morphTargetInfluences;
      if (!influences) continue;
      const base = this.blendedWeights(entry);
      for (let i = 0; i < influences.length; i += 1) influences[i] = base[i] ?? 0;
      if (entry.look) {
        const { x, y } = this.gaze;
        const add: Record<(typeof LOOK_KEYS)[number], number> = {
          LookLeft: Math.max(0, -x),
          LookRight: Math.max(0, x),
          LookUp: Math.max(0, y),
          LookDown: Math.max(0, -y),
        };
        for (const key of LOOK_KEYS) {
          const index = entry.look[key];
          if (index >= 0) influences[index] = Math.min(1, (influences[index] ?? 0) + add[key]);
        }
      }
      if (entry.mouth && level > 0) {
        const { open, round, closed } = entry.mouth;
        influences[open] = Math.min(1, (influences[open] ?? 0) + level * MOUTH_OPEN);
        if (round >= 0)
          influences[round] = Math.min(1, (influences[round] ?? 0) + level * MOUTH_ROUND);
        if (closed >= 0) influences[closed] = (influences[closed] ?? 0) * (1 - level);
      }
    }
  }

  private blendedWeights(entry: MorphMesh): ArrayLike<number> {
    const actions = [this.action, this.fading].filter(
      (a): a is AnimationAction => a !== null && a.enabled,
    );
    const n = entry.rest.length;
    const sum = new Array<number>(n).fill(0);
    let weight = 0;
    for (const action of actions) {
      const w = actions.length === 1 ? 1 : action.getEffectiveWeight();
      if (w <= 0) continue;
      const values = this.trackValues(action, entry.mesh);
      if (!values) continue;
      const snap = HAPPY_SNAP_CLIPS.has(action.getClip().name) ? entry.happy : -1;
      for (let i = 0; i < n; i += 1) {
        const value = values[i] ?? 0;
        sum[i]! += (i === snap ? snapHappy(value) : value) * w;
      }
      weight += w;
    }
    if (weight === 0) return entry.rest;
    if (weight >= 1) return sum.map((v) => v / weight);
    return sum.map((v, i) => v + (entry.rest[i] ?? 0) * (1 - weight));
  }

  private trackValues(action: AnimationAction, mesh: Mesh): ArrayLike<number> | null {
    const clip = action.getClip();
    const trackName = `${mesh.name}.morphTargetInfluences`;
    const cacheKey = `${clip.uuid}|${trackName}`;
    let interpolant = this.interpolants.get(cacheKey);
    if (!interpolant) {
      const track = clip.tracks.find((t) => t.name === trackName);
      if (!track) return null;
      // createInterpolant() exists at runtime (set by the track's interpolation mode) but is not typed.
      interpolant = (track as unknown as { createInterpolant(): Interpolant }).createInterpolant();
      this.interpolants.set(cacheKey, interpolant);
    }
    return interpolant.evaluate(Math.min(action.time, clip.duration));
  }

  private saveBones(): Float64Array {
    const values: number[] = [];
    this.root.traverse((o) => {
      values.push(...o.position.toArray(), ...o.quaternion.toArray(), ...o.scale.toArray());
    });
    return Float64Array.from(values);
  }

  private restoreBones(saved: Float64Array): void {
    let i = 0;
    this.root.traverse((o) => {
      o.position.fromArray(saved, i);
      o.quaternion.fromArray(saved, i + 3);
      o.scale.fromArray(saved, i + 7);
      i += 10;
    });
    this.root.updateMatrixWorld(true);
  }

  private updateCamera(): void {
    const container = this.opts.container;
    const w = container.clientWidth;
    const h = container.clientHeight;
    if (w === 0 || h === 0) return;
    const camera = this.perspective;
    const f = this.framing;
    if (f && f.size > 0) {
      // Vie's square is the "full" view; the canvas is a window onto it that may extend past it.
      camera.aspect = 1;
      camera.setViewOffset(f.size, f.size, -f.x, -f.y, w, h);
    } else {
      camera.clearViewOffset();
      camera.aspect = w / h;
    }
    camera.updateProjectionMatrix();
  }

  /** Holds the first frame until the browser has compiled the shaders beside the page. */
  private async createCompiledContext(): Promise<void> {
    this.loop.pause();
    this.createContext();
    await this.renderer?.compileAsync(this.scene, this.camera);
    this.loop.resume();
  }

  private createContext(): void {
    const canvas = document.createElement('canvas');
    canvas.className = 'block h-full w-full';
    canvas.setAttribute('aria-hidden', 'true');
    let renderer: WebGLRenderer;
    try {
      renderer = new WebGLRenderer({
        canvas,
        alpha: true,
        antialias: true,
        powerPreference: 'low-power',
        failIfMajorPerformanceCaveat: this.opts.refuseSoftwareGl ?? true,
      });
    } catch (error) {
      throw new VieUnavailableError('WebGL is not available', { cause: error });
    }
    renderer.setClearColor(0x000000, 0);
    // The environment: a uniform colour, like the Blender world, so clearcoat has something to reflect.
    const envScene = new Scene();
    envScene.background = new Color(ENV_COLOR);
    const pmrem = new PMREMGenerator(renderer);
    this.envTarget = pmrem.fromScene(envScene, 0, 0.1, 10);
    pmrem.dispose();
    this.scene.environment = this.envTarget.texture;
    this.scene.environmentIntensity = ENV_INTENSITY;

    canvas.addEventListener('webglcontextlost', this.onLost);
    canvas.addEventListener('webglcontextrestored', this.onRestored);
    this.canvas = canvas;
    this.renderer = renderer;
    this.opts.container.appendChild(canvas);
    this.resizeObserver = new ResizeObserver(() => this.resize());
    this.resizeObserver.observe(this.opts.container);
    this.resize();
    this.invalidate();
  }

  private destroyContext(): void {
    this.resizeObserver?.disconnect();
    this.resizeObserver = null;
    const canvas = this.canvas;
    if (canvas) {
      canvas.removeEventListener('webglcontextlost', this.onLost);
      canvas.removeEventListener('webglcontextrestored', this.onRestored);
      canvas.remove();
    }
    this.envTarget?.dispose();
    this.envTarget = null;
    this.scene.environment = null;
    // Geometry and textures were uploaded through this renderer: free them with the context.
    this.scene.traverse((object) => {
      const mesh = object as SkinnedMesh;
      mesh.geometry?.dispose();
      const materials = Array.isArray(mesh.material)
        ? mesh.material
        : mesh.material
          ? [mesh.material]
          : [];
      for (const material of materials) disposeTextures(material);
    });
    this.renderer?.dispose();
    this.renderer?.forceContextLoss();
    this.renderer = null;
    this.canvas = null;
  }

  private resize(): void {
    const renderer = this.renderer;
    if (!renderer) return;
    const { clientWidth: w, clientHeight: h } = this.opts.container;
    if (w === 0 || h === 0) return;
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, this.opts.maxPixelRatio ?? 2));
    renderer.setSize(w, h, false);
    this.updateCamera();
    this.invalidate();
  }

  private readonly onLost = (event: Event): void => {
    event.preventDefault(); // allows the browser to restore the context
    this.loop.pause();
    this.opts.onContextLost?.();
  };

  private readonly onRestored = (): void => {
    // What was drawn into the old context (the environment light) is gone, so all of it is rebuilt.
    this.destroyContext();
    this.createContext();
    if (this.active) this.loop.resume();
    this.opts.onContextRestored?.();
  };
}

/**
 * The GLB bytes are fetched once per URL and kept. Re-fetching on every mount made the WebView /
 * Chrome renderer process grow by about 1.5 MB per fetch in the mount/unmount stress test (plain
 * fetch, no Vie code involved), so the buffer is shared instead. A failed request is not cached.
 */
const modelBuffers = new Map<string, Promise<ArrayBuffer>>();

export function fetchBuffer(url: string): Promise<ArrayBuffer> {
  let pending = modelBuffers.get(url);
  if (!pending) {
    pending = fetch(url).then((response) => {
      if (!response.ok) throw new Error(`Vie: model request failed (${response.status})`);
      return response.arrayBuffer();
    });
    modelBuffers.set(url, pending);
    pending.catch(() => modelBuffers.delete(url));
  }
  return pending;
}

/** Forgets a cached file (the animal GLBs are dropped after their egg, the model is kept). */
export function forgetBuffer(url: string): void {
  modelBuffers.delete(url);
}

/**
 * The GLB's blush and eye-highlight materials use alpha-mask textures but carry no alphaMode, so
 * Three would draw them as opaque discs (Blender fades them out). Blend them, and do not let
 * them write depth so the blended edge never cuts into what is behind it.
 */
const SOFT_EDGE_MATERIALS = new Set(['M_Vie_Blush', 'M_Vie_Highlight']);
function enableSoftEdges(mesh: Mesh): void {
  const materials = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
  for (const material of materials) {
    if (!SOFT_EDGE_MATERIALS.has(material.name)) continue;
    material.transparent = true;
    material.depthWrite = false;
    material.forceSinglePass = true; // double-sided + blended would otherwise draw twice
    material.needsUpdate = true;
  }
}

function clamp(value: number): number {
  return Math.max(-1, Math.min(1, value));
}

function disposeTextures(material: Material, closeImages = false): void {
  for (const value of Object.values(material)) {
    if (!value || typeof value !== 'object' || !(value as Texture).isTexture) continue;
    const texture = value as Texture;
    texture.dispose();
    // GLTFLoader decodes images to ImageBitmaps; Three never closes them, and they hold native memory.
    const data = texture.source.data as { close?: () => void } | null;
    if (closeImages) data?.close?.();
  }
}

/**
 * The mouth lies a hair above the skin. When the voice opens it in a slumped pose (A05), its edge
 * would sink into the curved belly and look torn. The eyes share the material, so it gets its own.
 */
function keepMouthOnSkin(mesh: Mesh): void {
  const own = (material: Material) => {
    const copy = material.clone();
    copy.polygonOffset = true;
    copy.polygonOffsetUnits = MOUTH_DEPTH_LEAD;
    return copy;
  };
  mesh.material = Array.isArray(mesh.material) ? mesh.material.map(own) : own(mesh.material);
}

export function disposeMaterial(material: Material): void {
  disposeTextures(material, true);
  material.dispose();
}

export type { Object3D };
