# CH_Vie rig (KL-014B, refinement)

The rig is built on the approved V5 model and does not change it. `CH_Vie_master.blend` stays as V5 left it; the rig is written to a separate file. The first rig (v1) is archived in `rig_v1/` (scripts, `.blend`, GLB) and its review in `design/vie-3d/review/rig_v1/`.

## Files

| File | Role |
| --- | --- |
| `CH_Vie_master.blend` | V5 model (built by `build/vie_build.py`). The rig script only reads it. |
| `CH_Vie_rig.blend` | Rigged character. Rebuilt from scratch on every run. |
| `export/CH_Vie.glb` | Delivery file. |
| `build/vie_rig.py` | Builds the rig: Subdivision 1 applied, armature, weights, shape keys, drivers, actions. |
| `build/vie_rig_render.py` | Review sheets, the motion video and the deformation metrics. |
| `build/vie_rig_export.py` | Exports the GLB, then re-imports it and compares the vertices with Blender's own result. |

Run headless. `B` is the portable Blender 5.2.5.

```text
B --background --factory-startup --offline-mode --python assets/vie/build/vie_rig.py -- --stats design/vie-3d/review/rig/rig_stats.json
B --background --factory-startup --offline-mode --python assets/vie/build/vie_rig_render.py -- --out design/vie-3d/review/rig
B --background --factory-startup --offline-mode --python assets/vie/build/vie_rig_export.py -- --report design/vie-3d/review/rig/export_check.json
```

`vie_rig.py` opens the master and builds the rig into a new file. Running it again gives the same file, with no duplicate armature, shape keys, drivers or constraints. It refuses to write over the master.

## Bones

There are 16 bones, 15 of which deform. There is still no arm chain: each arm is one stretching bone.

| Bone | Parent | Use |
| --- | --- | --- |
| `root` | – | Does not deform. Position, rotation, flight (Z) and overall scale. It also holds the face controls. |
| `DEF-body` | root | Pivot on the hem line. Scaling it does the squash and stretch: (k, k, 1/k²) keeps the volume. Rotating it leans the whole body. |
| `DEF-body_mid` | DEF-body | Middle of the body: lean and twist. |
| `DEF-body_upper` | DEF-body_mid | Head and top of the body: lean and nod. |
| `DEF-lobe_front.L/.R`, `DEF-lobe_back.L/.R` | DEF-body | The lower lobes: controlled stretch and follow-through. |
| `DEF-shoulder.L/.R` | DEF-body_mid | Shoulder orbit. The arm slides over the body around a vertical axis through the body centre. |
| `DEF-shoulder_soft.L/.R` | DEF-body_mid | Follows the shoulder at half its rotation, so the skin between moves softly. Not animated by hand. |
| `DEF-paw.L/.R` | DEF-shoulder | Rigid paw. The pink pads are skinned 100% to this bone, so they cannot slide off the paw. |
| `DEF-arm.L/.R` | – (follows `DEF-shoulder` through Child Of) | Jelly arm (new). Runs from 7 cm inside the body, under the arm root, to the paw centre, and stretches to the paw. |

There are 6 constraints, all baked on export:

- `Half orbit`: Copy Rotation on each `DEF-shoulder_soft`, influence 0.5.
- `Shoulder`: Child Of on each `DEF-arm`, targeting `DEF-shoulder` with every channel on. It does exactly what parenting did.
- `Jelly stretch`: Stretch To on each `DEF-arm`, aimed at the paw, with volume XZX and bulge 0.55, so a long arm gets a little thinner.

Why `DEF-arm` has no parent:

- Stretch To gives a clean rotation and scale in armature space.
- Under a squashed (non-uniformly scaled) parent, that becomes a sheared local matrix, which glTF's TRS cannot store.
- With the arm as a parent-less bone, the exported values are the clean result.
  - Before this change the GLB was off by up to 12.6 mm (Collapse).
  - Now it is off by at most 0.08 mm.
- The deformation in Blender did not change: across all 37 actions, at 3 frames each, no vertex moved more than 0.0004 mm.
- The validator therefore warns about "multiple root bones" (`root`, `DEF-arm.L`, `DEF-arm.R`). This is intended.
  - Parenting the arm to `root` would apply root motion twice through Child Of.
  - glTF allows several roots, and the GLB imports with all 16 joints.

In the neutral pose the paw sits at its rest place, `DEF-arm` has its rest length, and the mesh is identical to V5.

## Arm weights

- The paw (above 5.5 cm over the arm root's tangent plane) is rigid on `DEF-paw`. Between 1.2 and 5.5 cm the skin blends from the arm into the paw.
- `DEF-arm` carries the arm root skin, from 8.5 cm under that plane up to the paw, within 40 cm of the paw centre. A far paw pulls a soft tube out of the body instead of sliding the whole side.
- The arm weights are Laplacian-smoothed (30 passes) within 48 cm of each paw centre. The face beyond that keeps its weights.
- At most 4 influences per vertex. Weights below 0.01 are dropped and the rest normalised.

## Poses: paw targets

Pose conventions in `library()`:

- `orbit(L=(fwd, up))` takes degrees. Stay within about 34° forward and 30° up.
- `{"off": (out, up, forward)}`: metres from the orbited rest paw, in the orbit's frame. `"rot"` adds a world rotation in degrees (XYZ). Used for the small v1 poses.
- `{"at": (x, y, z), "frame": bone, "face": (x, y, z)}`: a point in the rest space of `frame` (default `DEF-body_mid`), so a paw on the eye follows the head.
  - The paw turns so its root side faces the arm root, which keeps the jelly arm a straight tube.
  - `face` then rolls it about the arm so the pads face that way.
- Named targets: `EYE_RUB`, `CHIN`, `HEART`, `CHEER`, `WAVE`, `REACH_UP`. The left paw is authored; the right one is mirrored.

Reach motions (`MOTION_Wave`, `EyeRub`, `Heart`, `Yawn`, `WindowPull`) are keyed on every frame. A monotone cubic runs through the keys channel by channel, so the paw follows a path round the body through a waypoint and does not cut through it.

- Heart: the paws go out to the side first, then up and in front. A low path under the cheeks drags the arm root skin into a web.
- Eye rub: the paws rise to eye level (target height 0.70 m) and cover the outer corners of the closed eyes.

## Window panel (rig check, not A02)

`window_hold()` and `window_pull()` place a thin panel in front of Vie: 0.90 m wide, 3 cm thick, with its top edge under the mouth.

- The paws grip the top edge 0.35 m either side of the panel centre. Closer grips fold the elbow.
- A press solver moves each paw down until its rigid surface (pads, plus the skin fully on the paw) touches the top face. The paw's leading point is centred over the panel's thickness.
- The solver runs again on the paw as it is actually posed. A squashed body shears the paw's parents, which the paw's own TRS cannot hold, so the keyed paw would otherwise land a few millimetres off.
- Each action stores the panel per keyed frame in `vie_panel` (frame, x, back-face y, top z), with the size in `vie_panel_size`. This lives only in the `.blend`; the GLB carries no panel. The panel in the review renders is drawn from these values.

## Face controls

The face controls are custom properties on the `root` pose bone, each 0–1. Each one drives one shape key. On export they are baked into the morph weights.

| Property | Shape key | Mesh |
| --- | --- | --- |
| `eye_L_blink`, `eye_L_half`, `eye_L_happy`, `eye_L_wide` | `Blink`, `HalfClosed`, `Happy`, `Wide` | `CH_Vie_Eye.L` |
| `eye_L_look_left/right/up/down` | `LookLeft`, `LookRight`, `LookUp`, `LookDown` | `CH_Vie_Eye.L` |
| `eye_R_*` (same set) | same names | `CH_Vie_Eye.R` |
| `mouth_neutral`, `mouth_smile`, `mouth_happysmile`, `mouth_open`, `mouth_roundo`, `mouth_wide`, `mouth_closed`, `mouth_sad`, `mouth_yawn` | `Neutral`, `Smile`, `HappySmile`, `Open`, `RoundO`, `Wide`, `Closed`, `Sad`, `Yawn` | `CH_Vie_Mouth` |

Notes:

- Each eye mesh includes its highlights, so the highlights move with the eye and keep the same relationship to it.
- Tired is sleepy, not grumpy: `half` 0.78 with `look_down` 0.45, a small round mouth (`roundo` 0.40, `closed` 0.45) instead of `sad`, a tilted head and a slightly sunk body. The lid stays round and keeps its highlight.
  - Adding `happy` or `blink` on top turns the eye into a squint or a dark slit, which reads as smug or grumpy.
  - Sleeping is `blink` = 1.
- For cursor tracking, drive the four look weights of each eye from the target direction (left/right and up/down pairs). Each eye has its own set.

## Actions (37)

All actions are on the armature. Each one exports as one glTF animation with the same name.

- `REST`
- `EXP_*`, one per expression: Happy, Excited, Curious, Thinking, Surprised, Tired, Sleeping, Giggling, Speaking.
- `POSE_*`: WaveOne, WaveTwo, Thinking, Heart, EyeRub, Sleeping, Yawn, WindowHold, WindowPull.
- `DEFORM_*`: Neutral, Squash, Stretch, SideLean, LeanForward, ArmExtend, ArmRaise, Reach, Collapse.
- `MOTION_*`, rig tests only and not production animations: Blink (loops), Wave, EyeRub, Heart, Yawn, WindowPull, SquashStretch (loops), Gaze (loops), Mouth. EyeRub, Heart, Yawn and WindowPull are new.

The `EXP_`, `POSE_` and `DEFORM_` actions each hold one pose. Each action stores custom properties: `loop` and `kind`.

## Fold metric

`vie_rig_render.py` writes `deform_metrics.json`. A body triangle counts as **folded** when the surface itself turns over:

- For every vertex, the local rotation of its 3-ring neighbourhood is fitted (Kabsch).
- A triangle is folded when at least 2 of its corners have a posed normal that points against the rest normal turned by that rotation.

The old v1 count, "flipped against the rest normal", is still written as `flipped_vs_rest`. It also counts every triangle that only turned with the body: a raised arm or a leaning head turns hundreds of correct triangles past 90°.

How the new metric was checked (its threshold was not tuned to make the numbers smaller):

| Test | Old metric | New metric |
| --- | --- | --- |
| Whole body turned rigidly by 180° | 7,759 | 0 |
| Paw block turned rigidly by 120° | 0 | 0 |
| 24 triangles folded on purpose inside one band | 26 | 26, including all 24 |

- On the real actions, the triangles it counts sit where the renders show the surface turning over.
- A visible skin crease that does not turn over is not counted. Creases are judged on the renders.
- Near the threshold the count is uncertain by about ±4 triangles between sampling tools.

Other values per action: volume ratio against rest, triangle area range, decal (eyes, mouth, blush) distance to the skin, paw–torso clearance, and for window actions the paw–panel gap and the torso–panel clearance.

## GLB

| Property | Value |
| --- | --- |
| Meshes | 8 |
| Triangles | 12,312 |
| Materials | 5 |
| Skin joints | 16 (`root` included, as the hierarchy root) |
| Influences | At most 4 per vertex; weights sum to 1 |
| Morph targets | Eyes 8 each, mouth 9; names in `extras.targetNames` |
| Animations | 37. Every action is sampled. The constraints and drivers are baked into joint TRS and morph weights; nothing depends on Blender constraints or drivers at runtime. |

Round trip: export, then import into an empty scene and compare posed frames vertex by vertex with Blender.

- Worst action: Sleeping, 0.082 mm.
- Rest pose: 0.0002 mm.
- File size: 1.04 MB.
- Details are in `design/vie-3d/review/rig/export_check.json`.

## Known limitations

- **Heart:** the paws meet in front of the chin with the pads forward, but the heart shape reads weakly.
  - The arm roots leave lumps and creases on the body.
  - Folded triangles: 6 (pose) and up to 15 during the motion's transitions.
- **Eye rub:** 8–11 folded triangles. A diagonal crease from head to body is visible as the paws leave the eyes.
- **Other folded triangles:**

  | Action | Folded | Where |
  | --- | --- | --- |
  | `DEFORM_Reach` | 10 | creases on the belly |
  | `MOTION_WindowPull` | 11 | slight crease near the shoulder |
  | Thinking | 7 | |
  | Giggling | 4–8 | |

  Excited shows a soft crease but no folded triangles.
- **Yawn:** an arms-up stretch with the mouth open. There is no phase with a paw at the mouth.
- **Window panel:** the panel data (`vie_panel`) is only in the `.blend`. The GLB carries no panel (`export_extras` is off).
- **Validator:** one WARN, "multiple root bones". It is intended (see Bones).

## Technical debt for animation production (KL-014C)

KL-014B was accepted conditionally. These deformations are recorded for the animation production step. They are not a rig revision and the V5 master stays fixed.

- **Heart:** weak heart shape, lumps and creases at the arm roots, folded triangles.
- **Eye rub:** a diagonal crease from head to body as the paws leave the eyes.
- **Thinking:** 7 folded triangles.
- **Giggling:** 4–8 folded triangles.
- **Wave one / wave two / yawn:** in the Three.js runtime the raised arm looks stretched and washed out. The multi-root check shows no transform error (see below), so this is the deformation itself.

## Runtime check in Three.js (KL-014C)

- Plain Three.js 0.187.0 with `GLTFLoader` and `AnimationMixer`. Renderer code is in `apps/desktop/src/vie/`.
- The skinned Body evaluated in Three differs from the Blender-evaluated Body by at most 0.555 mm (`MOTION_Wave`, middle of the clip) over 74 samples of all 37 clips. Mean of the per-sample means: 0.011 mm. The two `DEF-arm` roots cause no double transform or scale error.
- Alpha-mask textures on `M_Vie_Blush` and `M_Vie_Highlight` carry no `alphaMode` in the GLB. The runtime sets them to blended, no depth write, single pass.
- Measurements and visual comparison: `design/vie-3d/review/runtime/` (gitignored).

## KL-014C decision record (owner approval, conditional)

- **RAM target:** extra RAM with active 3D is now ≤ 100 MB (was 30 MB). The Chrome measurement (+94 MB for the whole process tree, +12 MB JS heap) fits this. It is not a WebView2 number.
- **Architecture:** plain Three.js stays. No alternative renderer, no hybrid system, no new optimisation round.
- **Deferred to KL-014G (integration):** real Tauri/WebView2 and tray measurements (process tree RAM, GPU memory, tray CPU 0–0.5%).
- **CSP requirement for KL-014G, not applied yet:** the production CSP blocks the GLB fetch. The smallest verified change is `connect-src 'self' blob: ipc: http://ipc.localhost` (`img-src` unchanged). `tauri.conf.json` is untouched until the integration step; until then the app would show the static WebP fallback.
- **Kept as they are:** resource cleanup, on-demand render (0 FPS idle, 30 FPS animating), WebP fallback, reduced-motion and 3D-off modes.
- **Rig technical debt** (see above) is kept for the animation stage.

## Core animations (KL-014D)

The core clips are built on the KL-014B rig and the V5 model. The rig file, the master and `CH_Vie.glb` are unchanged; the animation file is a new file opened from the rig.

### Files

| File | Content |
| --- | --- |
| `CH_Vie_anim.blend` | Rig plus 28 actions: 18 core clips, `REST` and the 9 `EXP_*` expression poses from the rig |
| `export/CH_Vie_anim.glb` | Same 28 actions as glTF animations (Blender action name = clip name) |
| `export/FX_Stars.glb` | Reusable pastel star FX for A03: 5 stars (each one mesh with a fill and a darker, 22 % larger rim primitive: 10 three.js meshes), 250 triangles, 5 clips of 2 s. Not part of the character GLB |
| `anim/manifests/<clip>.json`, `index.json` | One manifest per clip: frames, duration, loop, start and end pose, root motion, contacts, sound-cue markers (timing only, no audio) |
| `build/vie_anim_core.py` | Builds the blend, the manifests and `FX_Stars.glb` |
| `build/vie_anim_export.py` | GLB export plus round-trip check against Blender |
| `build/vie_anim_check.py` | Deformation and contact metrics (folded triangles, volume, decal gap, A02 panel) |
| `build/vie_anim_render.py` | Review MP4s and the front orthographic compare stills |

Rebuild in this order (headless, from `assets/vie/build`):

```text
blender --background --factory-startup --offline-mode --python vie_anim_core.py
blender --background --factory-startup --offline-mode --python vie_anim_export.py -- --report <review>/export_report.json
blender --background --factory-startup --offline-mode --python vie_anim_check.py -- --blend ../CH_Vie_anim.blend --out <review>/anim_metrics.json
blender --background --factory-startup --offline-mode --python vie_anim_render.py -- --out <review> --ffmpeg <ffmpeg.exe> --compare
```

A rebuild of core plus export gives a byte-identical GLB.

### Clips (30 fps)

| Group | Clips (frames) | Notes |
| --- | --- | --- |
| A01 WakeUp | `A01_WakeUp` (90) | Sleep pose → eye rub (paws on the cheeks, below the eyes) → yawn/stretch → smile, lift-off |
| A02 NotificationPull | `_In` (90, 2.97 s), `_Hold` (36), `_Out` (24) | Peek from behind the panel edge → step in front → one paw grips the front face → anticipation → two tugs (Vie leans back and strains, then the panel gives and slides) → settle squash → release and wave on the "Heyyy" cue → grip again. Out: Vie slips behind the panel as it closes. Root motion: In (4.10, y 0.46) → 0.08 m, Out 0.08 → (1.30, y 0.46) m. Panel timeline and paw contacts in the manifest |
| A03 Celebration | `A03_Celebration` (60) | Hop with a slight turn (24°), paws up, arc eyes. Stars are a separate FX file. Not bound to Stop, no auto trigger |
| A04 Thinking | `_In` (40), `_Hold` (45), `_Out` (18) | Lean, paw to chin/cheek (shorter arm than the first pass), short eye movement |
| A05 Depleted | `A05_Depleted` (60) | Drift down and spread, droopy lids. No auto trigger |
| A06 Sleep / Wake | `A06_Sleep_In` (60), `A06_Sleep_Breath` (60), `A06_Wake` (30) | Breath is a single cycle; the caller decides whether to repeat it |
| A07 CalmIdle | `A07_Idle_Blink` (16), `_Float` (60), `_Tilt` (48), `_Paw` (45), `_Look` (60) | Independent one-shots from REST to REST |
| R01 ReadyToReview | `R01_ReadyToReview` (42) | Bright open eyes, smile, one-paw wave carried by paw roll (±38°), look toward the notification. No stars or confetti |

### Panel scale for A02

- 1 popup px = 0.00735 m. The screen edge is at x = 3.45 m; the panel rests with its left edge at x = 0.60 m.
- Panel left edge = 0.60 + offset_px × 0.00735. The panel spans y −0.02..0.02 m; Vie stays behind it (root y 0.46 m) until it steps in front to grip.
- The grip is on the front face (`grip_face: "front"`, paw gap held at 2 mm). Before and after the grip the paw passes a hover point 5 cm in front of the grip target, so it meets and leaves the face square on.
- While gripping, the root follows the panel edge: root x = (1 − grip) · authored x + grip · (edge − grip offset).

### Validation (KL-014D)

- **GLB:** 1,205,332 B, 12,312 triangles, max 4 influences, 16 joints, 28 animations. Worst Blender ↔ glTF round trip: 0.273 mm.
- **Three.js** (`design/vie-3d/review/runtime/tools/anim_check.mjs`, production `VieRenderer`, Chrome with a real GPU; not Tauri):
  - all 18 clip durations match the manifests;
  - drawing stops after every clip (0 frames in the following 500 ms), cap 30 fps;
  - every clip returns to REST within 0.6 mm, and an interrupt to REST lands at 0 mm;
  - chained clips join within 0.4 mm; root motion matches the manifests;
  - A02: the paw touches the front face on 39 (In), 36 (Hold) and 5 (Out) frames; one vertex enters the panel by 0.1 mm (In f89) and 0.2 mm (Out f5);
  - every non-A02 frame fits the 150 px front slot. A02_In starts off-screen and Out ends behind the panel by design.
- **Blender vs Three.js** (`anim_compare.py`, front orthographic, 8 poses): silhouette IoU 0.9976–0.9980, mean absolute body difference 0.014–0.020.
- **Review material:** `design/vie-3d/review/animations/core/` (gitignored).

### Known defects (KL-014D)

- Folded triangles (Blender, step 2): A01 8, A04 14–15, A02_In 17 (step 1: up to 19, in transitions). A04 counts more folds than the first pass although its visible crease is shorter. The diagonal forehead–shoulder crease in the A01 yawn stays visible.
- Arm stretch: A01 1.85 ×, A02 tug 1.64 ×, A04 1.59 ×, R01 1.47–1.54 ×.
- During the rub the eye decal sinks up to 10 mm into the body.
- A02 grips with one paw; a two-paw grip does not fit the rig without folding the shoulder. At popup 1x the gripping paw is only a few pixels.
- A03 stars were checked on the light background only.
- `VieRenderer.play` hard-cuts between clips (no crossfade). Crossfade and the trigger rules belong to KL-014G.
- Frame-rate numbers are from headless Chrome, not WebView2.

## Easter Eggs, companions and interactions (KL-014E)

The 11 eggs and 3 interactions are added to `CH_Vie_anim.blend` next to the KL-014D clips. The core clips are unchanged (27 of 28 animations are byte-identical in the GLB); only `EXP_Giggling` was rebuilt (E10: no paw under the chin, 0 folded triangles). Master, rig, `CH_Vie.glb` and `FX_Stars.glb` are unchanged.

### Files

| File | Content |
| --- | --- |
| `build/vie_anim_eggs.py` | Adds the 14 clips and the `EXP_Giggling` fix to `CH_Vie_anim.blend`, writes their manifests and the four on-demand GLBs below |
| `build/vie_companions.py` | Cat, dog and bird builders (separate designs, not recolours) and the heart FX |
| `build/vie_eggs_render.py` | Review MP4s, test frames, `companions_compare.png`, `readability_80_120_150.png` |
| `export/CP_Cat.glb` | Peach cat, 2,396 triangles, 12 draw calls, 92 KB, animation `E04_CatChase` |
| `export/CP_Dog.glb` | Cream/caramel puppy, 2,868 triangles, 16 draw calls, 104 KB, animation `E05_DogChase` |
| `export/CP_Bird.glb` | Mint bird, 1,868 triangles, 9 draw calls, 65 KB, animation `E06_BirdChase` |
| `export/FX_Heart.glb` | Pink heart FX, 360 triangles, 2 draw calls, 15 KB, animation `E01_Heart` |
| `anim/manifests/E*.json`, `I*.json` | Frames, duration, start/end pose, assets, sync, sound cues (timing only), effects, interrupt rules, safe area |

Each companion / FX GLB holds one animation named after the egg; its time runs from 0 to the Vie clip's end, so both mixers share one clock. They are loaded only when their egg plays.

Rebuild (headless, after `vie_anim_core.py`):

```text
blender --background --factory-startup --offline-mode --python vie_anim_eggs.py
blender --background --factory-startup --offline-mode --python vie_anim_export.py -- --report <review>/egg_export.json
blender --background --factory-startup --offline-mode --python vie_eggs_render.py -- --out <review> --ffmpeg <ffmpeg.exe> [--eggs E06_BirdChase] [--skip-stills]
```

### Clips (30 fps)

| Clip | Frames | Notes |
| --- | --- | --- |
| `E01_Heart` | 90 | Paws make a heart; pink heart FX rises and fades |
| `E02_SleepAccident` | 140 | Starts from sleep, dozes off sideways, catches itself, no impact |
| `E03_CuriousCursor` | 130 | Eyes → head/body → short flight toward the cursor side. Planned per cursor (below) |
| `E04_CatChase` | 210 | Cat walks in and sits; Vie giggles, flies after it, waves, flies home |
| `E05_DogChase` | 185 | Puppy play-bows; Vie startles a little (gap ≥ 0.55 m), giggles, waves, flies home |
| `E06_BirdChase` | 200 | Bird circles, perches near Vie; Vie follows, waves, lands on the origin |
| `E07_GhostTrick` | 110 | Fades (material opacity, depth write off below 1), reappears with a jelly settle; no blinking |
| `E08_StarPlay` | 120 | Plays with one A03 star (`FX_Stars.glb`, reused) |
| `E09_ClickWave` | 42 | R01's wave, shorter |
| `E10_Tickle` | 66 | Giggle with the fixed `EXP_Giggling` |
| `E11_ShortFlight` | 150 | Short loop flight left and right, back to REST |
| `I01_DragStretch` | 8 | Stretch while dragged (held on its last frame by the host) |
| `I02_ReleaseRebound` | 24 | Rebound from I01's last frame to REST (join 0 mm) |
| `I03_HeadPat` | 40 | Squash and happy eyes under the pat |

Wake on click reuses `A06_Wake`. E03 never flies onto the cursor: the lab planner (`lab_anim/curious.ts`) mirrors the clip for a cursor on the left, scales the flight by the cursor's offset inside a ±0.85 × ±0.35 m band, and measures Vie's projected outline against the cursor. If the full flight comes closer than 0.18 m it is shortened (binary search); if even the eye-only version does, the egg does not play. No global mouse tracking: the host passes one cursor position when it starts the egg.

### Runtime contract (lab, `lab_anim/eggs.ts`)

- Companion / FX load on demand; a cut while loading frees them and leaves Vie on REST.
- Vie's clip and the companion action start on the same frame and advance with the same delta (measured sync error 0 s).
- Any other clip started on Vie (for example `A02_NotificationPull_In`) cuts the egg at once; extras are removed and freed, Vie's materials restored.
- Reduced motion: eggs do not play and nothing is fetched. Hidden: 0 frames and the clip time does not move.
- This is a lab wrapper around `VieRenderer`; the production scheduler, triggers and crossfade belong to KL-014F/G.

### Validation (KL-014E)

- **GLB:** `CH_Vie_anim.glb` 2,001,212 B (2 MB target), 12,312 triangles, 42 animations, worst round trip 0.273 mm.
- **Blender metrics** (`vie_anim_check.py`): folded triangles E01 3, E08 6, E02 and E05 1, others 0; `EXP_Giggling` 0. Largest arm stretch 1.54 × (E06).
- **Three.js** (`eggs_check.mjs`, production `VieRenderer`, Chrome with a real GPU; not Tauri): all durations match; 29.7–30.7 fps while active in the final run (24–29 in an earlier run on a busy machine), 0 frames in the 500 ms after the end; every egg back to its memory and material baseline; every egg starts at 0 mm from its start pose and ends ≤ 1.2 mm from REST; every interrupt lands on REST at 0 mm; peak scene 15,180 triangles / 27 draw calls (E05, Vie alone 12,312).
- **Review material:** `design/vie-3d/review/animations/easter-eggs/` (gitignored).

### Known defects (KL-014E)

- Eggs that travel (E04, E05, E06, E11) leave the 150 px front slot; companions are mostly outside it. They need the wider stage of the safe area in their manifests (KL-014F).
- E07's faded frames look muddy on a dark background; E08's star is small at 80 px.
- `CH_Vie_anim.glb` is at the 2 MB target.
- One-frame paw contact overlaps: −1 cm in E01 (f49), −0.4 cm in E08 (f63).
- The E03 planner is lab code and takes 1–2 s for a full flight and up to 4.5 s for a shortened one; it should move off the main thread or be precomputed before production.
- Frame-rate numbers are from headless Chrome, not WebView2.

## Voice and sound (KL-014F)

Pre-generated audio lives in `assets/vie/audio/` (78 files, 0.36 MB). Inventory, licences, cue usage, mouth-sync findings,
reserved settings and known gaps: [audio/AUDIO.md](audio/AUDIO.md). The V5 model, `CH_Vie_anim.glb` and the approved
choreographies were not changed. The sound effects are not wired into the app.

Vie's voice (KL-016) is a separate, local set of recordings. It needed no change to the model, the rig or the clips: the
app starts a line on the clip's voice cue and drives the mouth's `Open`, `RoundO` and `Closed` shape keys from the
recording's own envelope and play position. In slumped poses (A05, slightly A04) the open mouth's edge sinks up to a few
millimetres into the belly, so the renderer draws the mouth with a small depth lead; the model itself is as approved.
See [DESKTOP.md](../../docs/DESKTOP.md).
