"""KL-014E: Vie Easter Eggs, interaction clips and companions.

Headless:
  blender --background --factory-startup --offline-mode --python vie_anim_eggs.py -- \
      [--blend ../CH_Vie_anim.blend] [--manifests ../anim/manifests] [--export ../export]

Opens the existing CH_Vie_anim.blend (KL-014D output; never the master or the rig), leaves the core clips and the
other EXP_* poses untouched, and (re)writes:

  E01_Heart, E02_SleepAccident, E03_CuriousCursor, E04_CatChase, E05_DogChase, E06_BirdChase, E07_GhostTrick,
  E08_StarPlay, E09_ClickWave, E10_Tickle, E11_ShortFlight     (Easter Eggs)
  I01_DragStretch, I02_ReleaseRebound, I03_HeadPat              (interaction clips; wake on click = A06_Wake)
  EXP_Giggling                                                  (fix: no paw pressed under the chin, no creases)

with the KL-014D clip system (channel keys sampled per frame), one manifest per clip and an extended index.json.
Then it exports the companions and the heart, each in its own small GLB with one animation named after its egg and
the same frame count as Vie's clip (start both on the same frame, drive both with the same delta):

  CP_Cat.glb (E04_CatChase), CP_Dog.glb (E05_DogChase), CP_Bird.glb (E06_BirdChase), FX_Heart.glb (E01_Heart)

E08 reuses FX_Star_2 from FX_Stars.glb (unchanged); its per-frame track is in the E08 manifest. E07's fade is an
opacity track in its manifest (the runtime fades Vie's materials).

Rig changes: none.
"""
import argparse
import importlib.util
import json
import math
import os
import re
import sys

import bpy
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
ASSET_DIR = os.path.dirname(HERE)


def load_mod(name):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, name + ".py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


core = load_mod("vie_anim_core")
CP = load_mod("vie_companions")
R = core.R
P, E, M, mirror, mirror_rot = core.P, core.E, core.M, core.mirror, core.mirror_rot
FPS = core.FPS
EGG_RE = re.compile(r"^(E\d\d|I\d\d)_")

VIE_HALF_W = 0.45      # Vie's half width with the arms at rest (m)
VIE_H = 0.955          # Vie's height (m)
SAFE = {"vie_root_x_m": [-0.85, 0.85], "vie_root_z_m": [-0.35, 0.35]}


def log(*a):
    print("[vie_anim_eggs]", *a, flush=True)


# ---------------------------------------------------------------- helpers

def seq(keys, carry=("loc",)):
    """Keys where the carried channels hold their last keyed value until keyed again (a travelling Vie)."""
    out, last = [], {}
    for f, k in keys:
        k = dict(k)
        for c in carry:
            if c in k:
                last[c] = k[c]
            elif c in last:
                k[c] = last[c]
        out.append((f, k))
    return out


def look(dx, dz, **kw):
    """Eye props looking at a point dx (screen right +) and dz (up +) metres from Vie's eyes."""
    d = {}
    lx = max(-1.0, min(1.0, dx / 0.6)) * 0.85
    if lx > 0.01:
        d["look_left"] = round(lx, 3)          # Vie's left = screen right (+X)
    elif lx < -0.01:
        d["look_right"] = round(-lx, 3)
    uz = dz / 0.5
    if uz > 0.01:
        d["look_up"] = round(min(1.0, uz) * 0.8, 3)
    elif uz < -0.01:
        d["look_down"] = round(min(1.0, -uz) * 0.6, 3)
    d.update(kw)
    return E(**d)


HAPPY = P(E(happy=1.0), M(happysmile=0.9))
WAVE_L = (0.525, -0.120, 0.630)                 # R01's raised L paw (pads to camera, outside the body outline)
WAVE_F = (0.0, -1.0, 0.1)


def wave(dx, ry, tz, side="L", eyes=None, **kw):
    """One beat of R01's wave on the given side (R mirrors)."""
    eyes = eyes if eyes is not None else E(wide=0.1)
    pt = (WAVE_L[0] + dx, WAVE_L[1], WAVE_L[2] - 0.4 * abs(dx))
    if side == "L":
        d = dict(up=(0, -3, tz), oL=(14, 30), pL=pt, wL=1.0, fL=WAVE_F, rL=(0, ry, 0))
    else:
        d = dict(up=(0, 3, -tz), oR=(14, 30), pR=mirror(pt), wR=1.0, fR=mirror(WAVE_F), rR=mirror_rot((0, ry, 0)))
    d.update(kw)
    return P(eyes, M(smile=0.8), d)


def wave_raise(side="L", eyes=None, **kw):
    eyes = eyes if eyes is not None else E(wide=0.1)
    if side == "L":
        d = dict(oL=(10, 14), pL=WAVE_L, wL=0.6, fL=WAVE_F)
    else:
        d = dict(oR=(10, 14), pR=mirror(WAVE_L), wR=0.6, fR=mirror(WAVE_F))
    d.update(kw)
    return P(eyes, M(smile=0.8), sq=1.01, **d)


def wave_keys(f0, side="L", eyes=None, step=4, **kw):
    """Raise at f0, five wave beats, lowered at the end: R01's values at the given pace."""
    beats = [(0.030, 38, -3), (-0.030, -38, -1), (0.030, 38, -3), (-0.022, -24, -1), (0.0, 0, -2)]
    out = [(f0, wave_raise(side, eyes, **kw))]
    for i, (dx, ry, tz) in enumerate(beats):
        out.append((f0 + 3 + i * step, wave(dx, ry, tz, side, eyes, **kw)))
    return out


def flap(a, b=6):
    """Calm arm flutter while flying: shoulders up a (fwd b)."""
    return dict(oL=(4, a), oR=(4, a))


def ramp(pose, fwd, w):
    """A both-paw IK pose on its way in or out: shoulder orbit fwd, IK weight w, same targets."""
    up = pose["oL"][1]
    return dict(pose, oL=(fwd, up), oR=(fwd, up), wL=w, wR=w)


# ---------------------------------------------------------------- clips

def eggs():
    C = []

    # ------------------------------------------------ E01 heart
    # paws held in front of the chest, pads in and to camera; shoulders orbit forward so the arm keeps its length
    # (probe: 3 folded triangles, stretch 1.06, pads clear of the skin)
    heartL = (0.200, -0.450, 0.420)
    heartF = (-0.45, -0.85, 0.25)
    hold = dict(oL=(40, 6), oR=(40, 6), pL=heartL, pR=mirror(heartL), fL=heartF, fR=mirror(heartF))
    C.append({"name": "E01_Heart", "kind": "easter_egg", "keys": [
        (1, {}),
        (8, P(E(half=0.15), M(smile=0.4), sq=0.96, wL=0.0, wR=0.0, **dict(hold, oL=(10, 4), oR=(10, 4)))),
        # IK weight leads the shoulder orbit: a forward orbit with a weak IK folds the arm (probe: o40 w0.3 = 62)
        (11, P(E(half=0.08, happy=0.3), M(smile=0.6), sq=0.99, **ramp(hold, 25, 0.4))),
        (13, P(E(happy=0.5), M(smile=0.75), sq=1.01, **ramp(hold, 34, 0.75))),
        (15, P(E(happy=0.65), M(smile=0.8), sq=1.02, wL=1.0, wR=1.0, **hold)),
        (20, P(E(happy=1.0), M(happysmile=0.9), sq=1.03, up=(-2, 0, 0), wL=1.0, wR=1.0, **hold)),
        (30, P(E(happy=1.0), M(happysmile=1.0), sq=0.98, up=(-2, 0, 0), lobe=1.0, wL=1.0, wR=1.0, **hold)),
        (38, P(E(happy=1.0), M(happysmile=0.9), sq=1.02, up=(-2, 0, 0), wL=1.0, wR=1.0, **hold)),
        (44, P(E(happy=0.8, look_left=0.2), M(happysmile=0.8), sq=1.0, wL=1.0, wR=1.0, **hold)),
        (47, P(look(0.15, 0.08, happy=0.5), M(happysmile=0.4, smile=0.5), sq=1.0, up=(-2, 0, 2), **ramp(hold, 34, 0.75))),
        (49, P(look(0.22, 0.13, happy=0.25), M(smile=0.8), up=(-3, 0, 3), **ramp(hold, 25, 0.4))),
        (52, P(look(0.30, 0.20, wide=0.1), M(smile=0.9), up=(-4, 0, 4), oL=(14, 8), oR=(14, 8), wL=0.2, wR=0.2)),
        (62, P(look(0.32, 0.36, wide=0.15), M(smile=0.9), up=(-6, 0, 6), oL=(6, 6), oR=(6, 6))),
        (72, P(look(0.38, 0.50, wide=0.1), M(smile=0.8), up=(-6, 0, 5), oL=(4, 4), oR=(4, 4))),
        (78, P(HAPPY, sq=1.03, up=(0, 0, 2), oL=(6, 8), oR=(6, 8))),
        (84, P(E(happy=0.4), M(smile=0.6), sq=0.99)),
        (90, {})], "end_pose": "REST",
        "cues": [(14, "paws", None), (18, "heart_pop", None), (30, "heart_pulse", None), (80, "heart_fade", None)],
        "egg": {
            "fx": {"kind": "heart", "glb": "assets/vie/export/FX_Heart.glb", "node": "FX_Heart",
                   "animation": "E01_Heart", "frames": [18, 82], "fade": [[62, 1.0], [80, 0.0]],
                   "track": [(1, {"x": 0.0, "y": -0.62, "z": 0.42, "scale": 0.0}), (17, {"scale": 0.0}),
                             (18, {"scale": 0.4}), (30, {"scale": 1.4}), (34, {"scale": 1.55}),
                             (38, {"scale": 1.4}), (42, {"scale": 1.5}),
                             (44, {"x": 0.0, "z": 0.42, "spin": 0.0}),
                             (62, {"x": 0.30, "y": -0.60, "z": 0.75, "scale": 1.3, "spin": -8.0}),
                             (80, {"x": 0.38, "y": -0.56, "z": 1.0, "scale": 0.7, "spin": 6.0}),
                             (82, {"scale": 0.0}), (90, {})]},
            "note": "Paws come together in front of the chest (not an anatomical heart); a separate light pink heart "
                    "grows between them, pulses, then floats up beside the face (never over it) while it fades. The "
                    "GLB animates position and scale; the runtime fades the heart's opacity over the fade frames.",
        }})

    # ------------------------------------------------ E02 sleep accident
    S = core.SLEEP
    C.append({"name": "E02_SleepAccident", "kind": "easter_egg", "keys": seq([
        (1, S),
        (12, P(S, sq=0.955, loc=(0, 0, -0.016))),
        (22, P(S, loc=(0, 0, -0.02))),
        (40, P(S, sq=0.95, loc=(-0.015, 0, -0.10), lean=(0, -4, 0))),
        (56, P(S, loc=(-0.03, 0, -0.21), lean=(0, -8, 0))),
        (70, P(S, sq=0.945, loc=(-0.04, 0, -0.29), lean=(0, -10, 0))),
        (75, P(S, sq=0.93, loc=(-0.04, 0, -0.30), lean=(0, -10, 0))),
        (79, P(E(wide=1.0), M(roundo=0.7), sq=1.08, loc=(-0.04, 0, -0.26), lean=(0, -4, 0), oL=(0, 14), oR=(0, 14),
               up=(-3, 0, 0))),
        (85, P(E(wide=0.6, look_down=0.6), M(roundo=0.5), sq=0.98, loc=(-0.04, 0, -0.27), up=(5, 0, 0),
               oL=(2, 6), oR=(2, 6))),
        (91, P(E(wide=0.5, look_right=0.6, look_down=0.2), M(roundo=0.4), up=(2, 0, -5))),
        (97, P(E(wide=0.5, look_left=0.6, look_down=0.1), M(roundo=0.35), up=(2, 0, 5))),
        (102, P(E(wide=0.2), M(closed=0.5, smile=0.2), sq=0.92, loc=(-0.03, 0, -0.28), oL=(0, -6), oR=(0, -6))),
        (108, P(E(wide=0.3), M(closed=0.4), sq=1.08, loc=(-0.02, 0, -0.18), **flap(24))),
        (114, P(E(wide=0.2), M(closed=0.3), sq=1.03, loc=(-0.01, 0, -0.06), **flap(6))),
        (120, P(E(wide=0.1), M(smile=0.4), sq=1.04, loc=(0, 0, 0.04), **flap(22))),
        (126, P(E(happy=0.7), M(smile=0.8, wide=0.1), sq=0.98, loc=(0, 0, 0.02), mid=(0, 4, 0), up=(2, 3, 0))),
        (132, P(E(happy=0.5), M(smile=0.7), loc=(0, 0, 0.0), mid=(0, 3, 0))),
        (140, {})]), "start_pose": "SLEEP", "end_pose": "REST",
        "cues": [(24, "slide", None), (79, "startle", None), (108, "lift", None), (126, "sheepish", None)],
        "egg": {"safe_area_extra": "needs 0.35 m of free space below Vie's resting root (the slide); no floor contact,"
                                   " no splat, no sticking to the screen edge",
                "note": "Asleep in a corner, Vie slowly slides down, startles, looks around and lifts back up."}})

    # ------------------------------------------------ E03 curious cursor
    # Directional content lives only on the root (loc, rot y lean, rot z turn) and the eye look props: the runtime
    # strips those from the clip and drives them toward the actual cursor; everything else plays as authored.
    C.append({"name": "E03_CuriousCursor", "kind": "easter_egg", "keys": seq([
        (1, {}),
        (6, P(E(look_left=0.5, look_up=0.4, wide=0.2))),
        (12, P(E(look_left=0.8, look_up=0.6, wide=0.4), M(roundo=0.3))),
        (18, P(E(look_left=0.8, look_up=0.6, wide=0.4), M(roundo=0.3), rot=(0, 4, 10))),
        (24, P(E(look_left=0.75, look_up=0.55, wide=0.3), M(smile=0.4), sq=1.02, rot=(0, 5, 14))),
        (28, P(E(look_left=0.75, look_up=0.55, wide=0.3), M(smile=0.4), sq=0.95, rot=(0, 3, 14))),
        (34, P(E(look_left=0.7, look_up=0.5, wide=0.3), M(smile=0.5), sq=1.06, loc=(0.05, 0, 0.03), rot=(0, 8, 14),
               **flap(20))),
        (46, P(E(look_left=0.6, look_up=0.45, wide=0.3), M(smile=0.5), loc=(0.18, 0, 0.07), rot=(0, 6, 12),
               **flap(8))),
        (56, P(E(look_left=0.5, look_up=0.4, wide=0.35), M(roundo=0.3), sq=0.97, loc=(0.25, 0, 0.08),
               rot=(0, 1, 12))),
        (62, P(E(look_left=0.5, look_up=0.45, L_wide=0.45, R_wide=0.1), M(roundo=0.45), sq=1.01, rot=(0, -4, 10),
               mid=(0, 5, 0))),
        (76, P(E(look_left=0.5, look_up=0.45, L_wide=0.45, R_wide=0.1), M(roundo=0.4), rot=(0, -5, 10),
               mid=(0, 5, 0))),
        (78, P(E(look_left=0.5, look_up=0.45, blink=1.0), M(roundo=0.3), rot=(0, -5, 10), mid=(0, 5, 0))),
        (80, P(E(look_left=0.5, look_up=0.45, wide=0.2), M(roundo=0.3), rot=(0, -4, 10), mid=(0, 4, 0))),
        (90, P(E(happy=0.5), M(smile=0.7), sq=1.02, rot=(0, 0, 8))),
        (96, P(E(happy=0.2), M(smile=0.6), sq=0.97, rot=(0, 2, 4))),
        (104, P(M(smile=0.5), loc=(0.15, 0, 0.07), rot=(0, -6, 2), **flap(16))),
        (116, P(M(smile=0.5), loc=(0.03, 0, 0.02), rot=(0, -2, 0), **flap(6))),
        (124, P(sq=0.98, loc=(0, 0, 0))),
        (130, {})]), "end_pose": "REST",
        "cues": [(6, "notice", None), (34, "fly", None), (62, "curious", None), (104, "return", None)],
        "egg": {"parametric": {
            "nominal_cursor_m": [0.85, 0.85],
            "directional_channels": ["root location", "root rotation y (lean) and z (turn)", "eye look morphs"],
            "phases": {"eyes": [6, 12], "turn": [14, 24], "flight": [30, 56], "hold": [56, 96], "return": [96, 124]},
            "min_silhouette_clearance_m": 0.18,
            "rule": "Vie flies to a safe point beside the cursor, never onto it; the canvas never takes pointer "
                    "events; the point is clamped to the safe area; no global mouse tracking (KL-014G)."},
            "note": "Eyes first, then the head and body turn a little, then a short flight to a safe point near the "
                    "cursor, a curious tilt, and back. Authored for a cursor up and to the right."}})

    # ------------------------------------------------ E04 cat chase
    home = (0.45, 0, 0.11)
    C.append({"name": "E04_CatChase", "kind": "easter_egg", "keys": seq([
        (1, {}),
        (10, P(E(look_left=0.7, wide=0.3))),
        (20, P(E(look_left=0.8, wide=0.4), M(roundo=0.3), up=(0, 0, 5), rot=(0, 0, 6))),
        (30, P(E(look_left=0.7, look_down=0.3, wide=0.3), M(smile=0.4), up=(0, 0, 5), rot=(0, 0, 6))),
        (44, P(HAPPY, sq=1.04, up=(0, 0, 4), rot=(0, 0, 8))),
        (52, P(E(wide=0.3, look_left=0.7, look_down=0.3), M(smile=0.8), up=(0, 0, 4), rot=(0, 0, 8))),
        (62, P(E(wide=0.3, look_left=0.6), M(smile=0.8), sq=0.93, lean=(0, -3, 0), rot=(0, 0, 8))),
        (66, P(E(happy=0.8), M(happysmile=1.0), sq=1.07, loc=(0.05, 0, 0.06), lean=(0, 9, 0), rot=(0, 0, 10),
               **flap(22))),
        (76, P(E(happy=0.8), M(happysmile=1.0), loc=(0.20, 0, 0.12), lean=(0, 10, 0), rot=(0, 0, 10), **flap(6))),
        (86, P(E(happy=0.6, look_left=0.4), M(happysmile=0.9), loc=(0.35, 0, 0.14), lean=(0, 8, 0), rot=(0, 0, 10),
               **flap(22))),
        (96, P(E(wide=0.2, look_left=0.5), M(smile=0.8), loc=(0.43, 0, 0.12), lean=(0, 4, 0), rot=(0, 0, 8),
               **flap(6))),
        (100, P(E(wide=0.3, look_left=0.5, look_down=0.5), M(roundo=0.3), sq=0.97, loc=(0.45, 0, 0.12),
                lean=(0, -3, 0), rot=(0, 0, 6))),
        (106, P(E(wide=0.4, look_left=0.6, look_down=0.5), M(smile=0.7), sq=1.01, loc=home, rot=(0, 0, 6))),
        (116, P(E(happy=1.0), M(happysmile=0.8, open=0.3), sq=0.95, lean=(0, -3, 0), rot=(0, 0, 6))),
        (120, P(E(happy=1.0), M(happysmile=0.7, open=0.5), sq=1.04, lean=(0, 3, 0), rot=(0, 0, 6))),
        (124, P(E(happy=1.0), M(happysmile=0.8, open=0.2), sq=0.97, rot=(0, 0, 6))),
        (130, P(E(look_left=0.7, look_down=0.3, wide=0.2), M(smile=0.8), rot=(0, 0, 6))),
        (140, P(E(look_left=0.9, wide=0.1), M(smile=0.8), up=(0, 0, 5), rot=(0, 0, 8))),
    ] + wave_keys(146, "L", E(wide=0.1, look_left=0.6), rot=(0, 0, 8)) + [
        (170, P(E(look_left=0.3), M(smile=0.6), oL=(4, 4))),
        (174, P(E(look_right=0.2), M(smile=0.6), sq=0.97)),
        (182, P(M(smile=0.6), loc=(0.30, 0, 0.10), lean=(0, -7, 0), rot=(0, 0, -8), **flap(18))),
        (192, P(M(smile=0.6), loc=(0.08, 0, 0.04), lean=(0, -5, 0), rot=(0, 0, -4), **flap(6))),
        (200, P(M(smile=0.5), sq=0.97, loc=(0, 0, 0))),
        (205, P(sq=1.01)),
        (210, {})]), "end_pose": "REST",
        "cues": [(10, "notice", None), (44, "giggle", None), (66, "chase", None), (116, "giggle", None),
                 (150, "bye", None)],
        "egg": {"companion": {"kind": "cat", "glb": "assets/vie/export/CP_Cat.glb", "node": "CP_Cat",
                              "animation": "E04_CatChase", "frames": [1, 210], "seed": 1,
                              "track": [(1, {"x": 1.55, "y": 0.1, "yaw": -50, "look": 0.0}),
                                        (36, {"x": 0.80, "yaw": -45, "look": 0.3}),
                                        (42, {"x": 0.80, "sit": 1.0, "look": 1.0, "yaw": -20, "wag": 0.6}),
                                        (62, {"sit": 1.0, "look": 1.0, "yaw": -20, "wag": 0.6}),
                                        (66, {"sit": 0.0, "yaw": 40, "look": 0.4, "wag": 0.0}),
                                        (100, {"x": 1.15, "yaw": 45, "look": 0.2}),
                                        (106, {"sit": 0.6, "look": 1.0, "yaw": 10}),
                                        (110, {"z": 0.0, "sit": 0.6}), (116, {"z": 0.07, "sit": 0.2}),
                                        (122, {"z": 0.0, "sit": 0.5}),
                                        (130, {"yaw": 45, "sit": 0.0, "look": 0.3}),
                                        (170, {"x": 2.3, "look": 0.0}), (210, {})]},
                "note": "The cat walks in on the ground band, sits and looks at Vie; Vie notices, giggles and happily "
                        "flies after it; the cat stops, looks back and hops; Vie waves it goodbye and flies home."}})

    # ------------------------------------------------ E05 dog chase
    away = (0.55, 0, 0.16)
    C.append({"name": "E05_DogChase", "kind": "easter_egg", "keys": seq([
        (1, {}),
        (14, P(E(look_right=0.6, wide=0.2))),
        (26, P(E(look_right=0.7, look_down=0.2), M(smile=0.3), up=(0, 0, -4))),
        (34, P(E(wide=0.4, look_right=0.7, look_down=0.3), M(roundo=0.3), up=(0, 0, -4))),
        (40, P(E(wide=1.0, look_right=0.6), M(roundo=0.8), sq=1.08, loc=(0, 0, 0.03), oL=(0, 14), oR=(0, 14),
               up=(-3, 0, 0))),
        (44, P(E(wide=0.7, look_right=0.6), M(roundo=0.5), sq=0.93, loc=(0, 0, 0.0), lean=(0, -4, 0))),
        (46, P(E(wide=0.8, look_right=0.5), M(roundo=0.6), sq=1.06, loc=(0.02, 0, 0.03), lean=(0, 8, 0),
               rot=(0, 0, 6), **flap(24))),
        (52, P(E(wide=0.7, look_right=0.6), M(roundo=0.5), loc=(0.15, 0, 0.10), lean=(0, 9, 0), rot=(0, 0, 6),
               **flap(6))),
        (58, P(E(wide=0.6, look_right=0.6), M(roundo=0.4), loc=(0.32, 0, 0.16), lean=(0, 8, 0), rot=(0, 0, 4),
               **flap(24))),
        (64, P(E(wide=0.5, look_right=0.6), M(roundo=0.3), loc=(0.47, 0, 0.18), lean=(0, 4, 0), **flap(8))),
        (72, P(E(wide=0.5, look_right=0.7, look_down=0.3), M(roundo=0.3), sq=0.98, loc=(0.55, 0, 0.18),
               lean=(0, -2, 0), rot=(0, 0, -6))),
        (80, P(HAPPY, sq=1.04, loc=away, rot=(0, 0, -8))),
        (86, P(E(happy=1.0), M(happysmile=0.8, open=0.3), sq=0.97, rot=(0, 0, -8))),
        (92, P(E(happy=0.8), M(smile=0.9), sq=1.02, rot=(0, 0, -8))),
    ] + wave_keys(100, "R", E(wide=0.1, look_right=0.4), rot=(0, 0, -8)) + [
        (122, P(E(look_right=0.4), M(smile=0.7), oR=(4, 4), rot=(0, 0, -6))),
        (128, P(M(smile=0.6), sq=0.97, rot=(0, 0, -4))),
        (136, P(M(smile=0.6), loc=(0.40, 0, 0.14), lean=(0, -7, 0), rot=(0, 0, -8), **flap(20))),
        (148, P(M(smile=0.6), loc=(0.18, 0, 0.08), lean=(0, -5, 0), rot=(0, 0, -4), **flap(6))),
        (160, P(M(smile=0.6), loc=(0.03, 0, 0.02), lean=(0, -1, 0), **flap(14))),
        (166, P(M(smile=0.6), sq=0.97, loc=(0, 0, 0))),
        (172, P(E(happy=0.4), M(smile=0.6), sq=1.01)),
        (185, {})]), "end_pose": "REST",
        "cues": [(30, "bark_play", None), (40, "startle", None), (46, "flee", None), (80, "giggle", None),
                 (104, "bye", None)],
        "egg": {"companion": {"kind": "dog", "glb": "assets/vie/export/CP_Dog.glb", "node": "CP_Dog",
                              "animation": "E05_DogChase", "frames": [1, 185], "seed": 2,
                              "track": [(1, {"x": -1.6, "y": 0.1, "yaw": 50, "look": 0.2}),
                                        (28, {"x": -0.75, "yaw": 45, "look": 0.6}),
                                        (30, {"x": -0.75, "bow": 0.0}),
                                        (34, {"bow": 1.0, "wag": 1.0, "look": 1.0, "yaw": 20}),
                                        (44, {"bow": 1.0, "wag": 1.0, "yaw": 20}),
                                        (46, {"x": -0.72, "bow": 0.0, "yaw": 45, "wag": 0.6, "look": 0.8}),
                                        (51, {"z": 0.05}), (56, {"x": -0.45, "z": 0.0}), (61, {"z": 0.05}),
                                        (66, {"x": -0.15, "z": 0.0}), (71, {"z": 0.04}),
                                        (76, {"x": -0.05, "z": 0.0, "yaw": 35}),
                                        (80, {"sit": 1.0, "look": 1.0, "wag": 1.0, "yaw": 25}),
                                        (110, {"sit": 1.0, "wag": 1.0, "yaw": 25}),
                                        (114, {"sit": 0.0, "yaw": -45, "look": 0.3, "wag": 0.3}),
                                        (150, {"x": -1.7, "look": 0.0}), (185, {})]},
                "note": "The puppy runs in and play-bows; Vie startles and flies away a little (never scared, the gap "
                        "stays above 0.55 m), sees it is a game, giggles, waves goodbye and flies home."}})

    # ------------------------------------------------ E06 bird chase
    perch = (0.40, 0, 0.10)
    C.append({"name": "E06_BirdChase", "kind": "easter_egg", "keys": seq([
        (1, {}),
        (8, P(E(look_right=0.5, look_up=0.5, wide=0.2))),
        (24, P(E(look_right=0.6, look_up=0.6, wide=0.4), M(roundo=0.3), up=(-3, 0, -4))),
        (40, P(E(look_right=0.55, look_up=0.5, wide=0.3), M(smile=0.5), up=(-3, 0, -4))),
        (47, P(E(look_right=0.45, look_up=0.6, wide=0.3), M(smile=0.6), up=(-3, 0, -3))),
        (55, P(E(look_right=0.55, look_up=0.8, wide=0.3), M(smile=0.6), up=(-4, 0, -4))),
        (63, P(E(look_right=0.7, look_up=0.6, wide=0.3), M(smile=0.6), up=(-3, 0, -5))),
        (70, P(E(look_right=0.55, look_up=0.45, wide=0.2), M(smile=0.6), up=(-3, 0, -4))),
        (76, P(E(happy=0.9), M(happysmile=0.9), sq=1.04, up=(-2, 0, -2))),
        (86, P(E(look_up=0.8, look_right=0.2, wide=0.3), M(smile=0.7), up=(-5, 0, 0))),
        (98, P(E(look_left=0.5, look_up=0.5, wide=0.3), M(smile=0.8), up=(-3, 0, 4))),
        (102, P(E(look_left=0.5, look_up=0.4, wide=0.3), M(smile=0.8), sq=0.94, lean=(0, -3, 0))),
        (106, P(E(happy=0.7), M(happysmile=1.0), sq=1.06, loc=(0.04, 0, 0.04), lean=(0, 8, 0), rot=(0, 0, 8),
                **flap(22))),
        (114, P(E(happy=0.6), M(happysmile=0.9), loc=(0.20, 0, 0.09), lean=(0, 8, 0), rot=(0, 0, 8), **flap(6))),
        (122, P(E(look_left=0.6, look_up=0.4), M(smile=0.8), loc=(0.35, 0, 0.11), lean=(0, 4, 0), rot=(0, 0, 6),
                **flap(22))),
        (130, P(E(look_left=0.7, look_up=0.4, wide=0.2), M(smile=0.8), sq=0.98, loc=perch, lean=(0, -2, 0),
                rot=(0, 0, 6))),
        (135, P(E(happy=0.8), M(happysmile=0.8), sq=1.02, loc=(0.40, 0, 0.14), rot=(0, 0, 6), **flap(12))),
        (140, P(E(happy=0.8), M(happysmile=0.8), sq=0.98, loc=perch, rot=(0, 0, 6), **flap(4))),
        (145, P(E(happy=0.8), M(happysmile=0.8), sq=1.02, loc=(0.40, 0, 0.14), rot=(0, 0, 6), **flap(12))),
        (150, P(E(look_left=0.6, look_up=0.5, wide=0.2), M(smile=0.8), sq=1.0, loc=perch, rot=(0, 0, 6))),
    ] + wave_keys(156, "L", E(wide=0.15, look_left=0.7, look_up=0.7), step=3, rot=(0, 0, 6)) + [
        (174, P(E(look_left=0.4, look_up=0.4), M(smile=0.7), oL=(4, 4), rot=(0, 0, 4))),
        (178, P(M(smile=0.6), sq=0.97)),
        (186, P(M(smile=0.6), loc=(0.20, 0, 0.07), lean=(0, -7, 0), rot=(0, 0, -6), **flap(18))),
        (194, P(M(smile=0.5), loc=(0.02, 0, 0.01), lean=(0, -2, 0), **flap(6))),
        (200, {"loc": (0, 0, 0)})]), "end_pose": "REST",       # seq carries loc: land back on the origin
        "cues": [(8, "notice", None), (76, "giggle", None), (106, "fly", None), (136, "chirp", None),
                 (146, "chirp", None), (159, "bye", None)],
        "egg": {"companion": {"kind": "bird", "glb": "assets/vie/export/CP_Bird.glb", "node": "CP_Bird",
                              "animation": "E06_BirdChase", "frames": [1, 200], "seed": 3,
                              "track": [(1, {"x": -1.5, "y": -0.05, "z": 1.3, "yaw": 25, "look": 0.6}),
                                        (40, {"x": -0.55, "z": 0.85, "yaw": 20, "look": 1.0}),
                                        (47, {"x": -0.43, "z": 0.97}), (55, {"x": -0.55, "z": 1.09}),
                                        (63, {"x": -0.67, "z": 0.97}), (70, {"x": -0.55, "z": 0.85}),
                                        (95, {"x": 0.25, "z": 1.18, "yaw": 25, "look": 0.6}),
                                        (122, {"x": 1.15, "z": 0.85, "yaw": 0, "look": 1.0}),
                                        (130, {"z": 0.85}), (135, {"z": 0.89}), (140, {"z": 0.85}),
                                        (145, {"z": 0.89}), (150, {"x": 1.15, "z": 0.85, "yaw": 0}),
                                        (156, {"x": 1.25, "z": 0.95, "yaw": 25, "look": 0.6}),
                                        (178, {"x": 2.1, "z": 1.8, "look": 0.0}), (200, {})]},
                "note": "A small bird flaps in, loops in front of Vie and crosses above its head; Vie follows it with "
                        "its eyes, flies after it, bobs in step with it, waves goodbye and flies home."}})

    # ------------------------------------------------ E07 ghost trick
    there = (-0.45, 0, 0.10)
    C.append({"name": "E07_GhostTrick", "kind": "easter_egg", "keys": seq([
        (1, {}),
        (6, P(E(half=0.35, look_right=0.3), M(smile=0.7), up=(0, 4, -3))),
        (12, P(E(half=0.4, look_left=0.2), M(smile=0.8, wide=0.2), sq=0.97, up=(0, 3, 2))),
        (16, P(E(happy=0.6), M(happysmile=0.6), sq=1.02)),
        (22, P(E(happy=0.6), M(happysmile=0.5), sq=1.04, loc=(0, 0, 0.03), oL=(2, 10), oR=(2, 10))),
        (29, P(E(happy=0.3), M(smile=0.5), sq=1.0, loc=(0, 0, 0.03))),
        (30, P(E(happy=0.3), M(smile=0.5), sq=1.0, loc=there)),
        (34, P(sq=0.98)),
        (36, P(E(wide=0.2), M(smile=0.4), sq=0.90)),
        (42, P(E(wide=0.3), M(roundo=0.3), sq=1.10, oL=(2, 12), oR=(2, 12))),
        (47, P(E(wide=0.2), M(smile=0.5), sq=0.95)),
        (52, P(E(happy=0.5), M(smile=0.7), sq=1.03)),
        (56, P(E(happy=0.7), M(smile=0.8), sq=1.0)),
        (60, P(HAPPY, sq=1.04, oL=(6, 24), oR=(6, 24))),
        (66, P(E(happy=0.8), M(smile=0.9), sq=1.0, oL=(4, 8), oR=(4, 8))),
        (72, P(E(happy=0.3), M(smile=0.7), sq=0.97, lean=(0, -3, 0))),
        (80, P(M(smile=0.6), loc=(-0.30, 0, 0.10), lean=(0, 6, 0), rot=(0, 0, 6), **flap(16))),
        (88, P(M(smile=0.6), loc=(-0.12, 0, 0.06), lean=(0, 5, 0), rot=(0, 0, 4), **flap(6))),
        (96, P(M(smile=0.5), loc=(0, 0, 0.01), lean=(0, 1, 0))),
        (100, P(sq=0.98, loc=(0, 0, 0))),
        (110, {})]), "end_pose": "REST",
        "cues": [(6, "mischief", None), (14, "fade_out", None), (34, "fade_in", None), (60, "tada", None)],
        "egg": {"opacity": [(1, 1.0), (14, 1.0), (28, 0.0), (34, 0.0), (50, 1.0), (110, 1.0)],
                "note": "A mischievous look, Vie fades out, reappears at another safe spot with a small jelly wobble, "
                        "says ta-da and floats home. Only Vie's opacity changes: no blinking, no flash, no particles. "
                        "The jump between frames 29 and 30 happens while Vie is fully transparent."}})

    # ------------------------------------------------ E08 star play
    # probe-checked targets (folded / stretch): palm 0 / 0.96, toss 0 / 0.94, catch 3 / 1.06
    palmL = (0.280, -0.420, 0.400)
    palmF = (0.0, -0.3, 1.0)
    tossL = (0.300, -0.420, 0.480)
    catchL = (0.200, -0.450, 0.420)
    catchF = (-0.45, -0.85, 0.25)
    palm = dict(oL=(34, 8), pL=palmL, fL=palmF)
    catch = dict(oL=(40, 6), oR=(40, 6), pL=catchL, pR=mirror(catchL), fL=catchF, fR=mirror(catchF))
    C.append({"name": "E08_StarPlay", "kind": "easter_egg", "bf": {"L": core.MID, "R": core.MID}, "keys": [
        (1, {}),
        (6, P(E(look_left=0.3, look_down=0.5), M(smile=0.5), wL=0.8, **palm)),
        (12, P(E(wide=0.3, look_left=0.3, look_down=0.6), M(smile=0.7), up=(4, 0, 2), wL=1.0, **palm)),
        (18, P(E(look_left=0.3, look_down=0.5), M(smile=0.7), sq=0.96, up=(4, 0, 2), wL=1.0,
               **dict(palm, pL=(palmL[0], palmL[1], palmL[2] - 0.04)))),
        (22, P(E(wide=0.3, look_left=0.2, look_up=0.2), M(roundo=0.3), sq=1.04, oL=(34, 16), pL=tossL, wL=1.0,
               fL=(0.0, -0.5, 0.9))),
        (30, P(E(look_up=0.6, look_left=0.3, wide=0.3), M(roundo=0.3), up=(-4, 0, 2), oL=(14, 10), wL=0.3,
               pL=tossL, fL=(0.0, -0.5, 0.9))),
        (40, P(E(look_up=1.0, look_left=0.15, wide=0.3), M(smile=0.6), up=(-7, 0, 1), oL=(4, 4))),
        (46, P(E(look_up=1.0, look_left=0.1, wide=0.3), M(smile=0.7), up=(-7, 0, 0))),
        (54, P(E(look_up=0.7, wide=0.4), M(roundo=0.4), up=(-5, 0, 0), wL=0.0, wR=0.0,
               **dict(catch, oL=(14, 8), oR=(14, 8)))),
        (57, P(E(look_up=0.5, wide=0.4), M(roundo=0.4), up=(-3.5, 0, 0), **ramp(catch, 25, 0.4))),
        (60, P(E(look_up=0.3, wide=0.4), M(roundo=0.4), up=(-2, 0, 0), **ramp(catch, 34, 0.75))),
        (62, P(E(look_up=0.15, wide=0.4), M(roundo=0.4), up=(-1, 0, 0), wL=1.0, wR=1.0, **catch)),
        (70, P(E(look_down=0.3, wide=0.4), M(roundo=0.5), sq=0.94, wL=1.0, wR=1.0, **catch)),
        (74, P(HAPPY, sq=1.04, wL=1.0, wR=1.0, **catch)),
        (80, P(HAPPY, sq=0.99, wL=1.0, wR=1.0, **catch)),
        (88, P(E(happy=1.0), M(happysmile=0.9), wL=1.0, wR=1.0, **catch)),
        (93, P(E(wide=0.3), M(roundo=0.3), wL=1.0, wR=1.0, **catch)),
        (98, P(E(happy=0.8), M(smile=0.8), wL=1.0, wR=1.0, **catch)),
        (101, P(E(happy=0.7), M(smile=0.75), **ramp(catch, 34, 0.75))),
        (104, P(E(happy=0.6), M(smile=0.7), oL=(16, 6), oR=(16, 6), wL=0.2, wR=0.2, pL=catchL, pR=mirror(catchL),
                fL=catchF, fR=mirror(catchF))),
        (110, P(E(happy=0.4), M(smile=0.6), oL=(2, 2), oR=(2, 2))),
        (120, {})], "end_pose": "REST",
        "cues": [(12, "star_appear", None), (22, "toss", None), (70, "catch", None), (95, "pop", None)],
        "egg": {"fx": {"kind": "star", "glb": "assets/vie/export/FX_Stars.glb", "node": "FX_Star_2",
                       "animation": None, "frames": [12, 98],
                       "track": [(1, {"x": 0.28, "y": -0.50, "z": 0.47, "scale": 0.0}), (11, {"scale": 0.0}),
                                 (12, {"scale": 0.3}), (16, {"x": 0.28, "y": -0.50, "z": 0.47, "scale": 1.0}),
                                 (18, {"z": 0.43}),
                                 (22, {"x": 0.30, "y": -0.50, "z": 0.55, "spin": 0.0}),
                                 (46, {"x": 0.12, "y": -0.55, "z": 1.30, "spin": 180.0}),
                                 (70, {"x": 0.0, "y": -0.58, "z": 0.48, "spin": 360.0}),
                                 (90, {"x": 0.0, "y": -0.58, "z": 0.48, "scale": 1.0}),
                                 (95, {"scale": 1.3}), (98, {"scale": 0.0}), (120, {})],
                       "note": "the yellow star of FX_Stars.glb (node FX_Star_2, mesh and materials reused, its A03 "
                               "animation not played); the runtime clones the node and drives it with this track"},
                "note": "Vie tosses a small pastel star up from its paw, follows it with its eyes and catches it with "
                        "both paws; the star pops softly."}})

    # ------------------------------------------------ E09 click wave
    C.append({"name": "E09_ClickWave", "kind": "easter_egg", "keys": [
        (1, {}), (4, P(E(wide=0.2), sq=0.98))] + wave_keys(8) + [
        (30, P(E(happy=0.4), M(smile=0.7), oL=(4, 4))),
        (42, {})], "end_pose": "REST", "cues": [(8, "wave", None)],
        "egg": {"note": "A short hello on click: R01's wave, faster; the raised paw stays outside the body outline, "
                        "pads to the camera, the arm not stretched."}})

    # ------------------------------------------------ E10 tickle
    C.append({"name": "E10_Tickle", "kind": "easter_egg", "keys": [
        (1, {}),
        (4, P(E(wide=0.7), M(roundo=0.5), sq=1.05, oL=(0, 10), oR=(0, 10))),
        (8, P(E(happy=1.0), M(happysmile=0.8, open=0.3), sq=0.94, lean=(0, 4, 0), rot=(0, 0, 5), oL=(6, 14),
              oR=(6, 4))),
        (12, P(E(happy=1.0), M(happysmile=0.6, open=0.6), sq=1.05, lean=(0, -4, 0), rot=(0, 0, -5), oL=(6, 4),
               oR=(6, 14))),
        (16, P(E(happy=1.0), M(happysmile=0.8, open=0.3), sq=0.95, lean=(0, 3.5, 0), rot=(0, 0, 4), oL=(6, 12),
               oR=(6, 4))),
        (20, P(E(happy=1.0), M(happysmile=0.6, open=0.6), sq=1.04, lean=(0, -3, 0), rot=(0, 0, -4), oL=(6, 4),
               oR=(6, 12))),
        (26, P(E(happy=1.0), M(happysmile=0.8, open=0.3), sq=0.96, lean=(0, 2.5, 0), rot=(0, 0, 3), oL=(5, 10),
               oR=(5, 4))),
        (32, P(E(happy=1.0), M(happysmile=0.7, open=0.5), sq=1.03, lean=(0, -2, 0), rot=(0, 0, -2), oL=(5, 4),
               oR=(5, 10))),
        (38, P(E(happy=1.0), M(happysmile=0.8, open=0.2), sq=0.97, lean=(0, 1.5, 0), rot=(0, 0, 2), oL=(4, 6),
               oR=(4, 6))),
        (44, P(E(happy=0.9), M(happysmile=0.8), sq=1.01)),
        (52, P(E(happy=0.6), M(smile=0.8))),
        (58, P(E(happy=0.3), M(smile=0.6))),
        (66, {})], "end_pose": "REST", "cues": [(8, "giggle", None)],
        "egg": {"note": "After several quick clicks: happy arc eyes, a giggling sway with light squash and stretch "
                        "and a natural open smile. No paw targets, so nothing presses into the body."}})

    # ------------------------------------------------ E11 short flight
    C.append({"name": "E11_ShortFlight", "kind": "easter_egg", "keys": seq([
        (1, {}),
        (8, P(E(half=0.1), M(smile=0.5), sq=0.93, oL=(0, -6), oR=(0, -6))),
        (16, P(E(wide=0.1), M(smile=0.7), sq=1.07, loc=(0, 0, 0.08), **flap(22))),
        (24, P(E(half=0.1, look_left=0.3), M(smile=0.6), loc=(0.10, 0, 0.13), lean=(0, 7, 0), rot=(0, 0, 8),
               **flap(8))),
        (32, P(E(half=0.1, look_left=0.3), M(smile=0.6), loc=(0.24, 0, 0.17), lean=(0, 8, 0), rot=(0, 0, 10),
               **flap(20))),
        (42, P(E(half=0.1, look_left=0.3), M(smile=0.6), loc=(0.42, 0, 0.19), lean=(0, 8, 0), rot=(0, 0, 10),
               **flap(8))),
        (52, P(E(look_right=0.3), M(smile=0.6), sq=0.98, loc=(0.56, 0, 0.19), lean=(0, -3, 0), rot=(0, 0, 4))),
        (58, P(E(look_right=0.5), M(smile=0.6), lean=(0, -2, 0), rot=(0, 0, -6), up=(0, 0, -3))),
        (64, P(E(look_right=0.4), M(smile=0.6), sq=0.97, rot=(0, 0, -8))),
        (70, P(E(half=0.1, look_right=0.3), M(smile=0.6), loc=(0.44, 0, 0.19), lean=(0, -7, 0), rot=(0, 0, -10),
               **flap(20))),
        (80, P(E(half=0.1, look_right=0.3), M(smile=0.6), loc=(0.15, 0, 0.17), lean=(0, -8, 0), rot=(0, 0, -10),
               **flap(8))),
        (92, P(E(half=0.1, look_right=0.3), M(smile=0.6), loc=(-0.25, 0, 0.19), lean=(0, -8, 0), rot=(0, 0, -10),
               **flap(20))),
        (104, P(E(look_left=0.2), M(smile=0.6), sq=0.98, loc=(-0.46, 0, 0.19), lean=(0, 3, 0), rot=(0, 0, -4))),
        (110, P(E(look_left=0.4), M(smile=0.7), rot=(0, 0, 6), up=(0, 0, 3))),
        (114, P(E(half=0.1, look_left=0.3), M(smile=0.6), loc=(-0.40, 0, 0.18), lean=(0, 6, 0), rot=(0, 0, 8),
                **flap(8))),
        (124, P(E(half=0.1), M(smile=0.6), loc=(-0.18, 0, 0.10), lean=(0, 6, 0), rot=(0, 0, 6), **flap(20))),
        (136, P(M(smile=0.6), sq=0.97, loc=(0, 0, 0.01), lean=(0, 1, 0))),
        (142, P(E(happy=0.3), M(smile=0.6), sq=1.01, loc=(0, 0, 0))),
        (150, {})]), "end_pose": "REST", "cues": [(16, "lift", None), (136, "land", None)],
        "egg": {"note": "A short calm flight along the safe band: lift, glide right, turn, glide left, turn, glide "
                        "home and settle. No legs, no walking: Vie floats like a little ghost."}})

    # ------------------------------------------------ interaction clips
    DRAG = P(E(wide=0.6), M(roundo=0.5, wide=0.2), sq=1.10, lobe=6.0, oL=(0, 10), oR=(0, 10))
    C.append({"name": "I01_DragStretch", "kind": "interaction", "keys": [
        (1, {}), (4, P(E(wide=0.4), M(roundo=0.4), sq=1.06, oL=(0, 8), oR=(0, 8))), (6, DRAG), (8, DRAG)],
        "end_pose": "DRAG",
        "egg": {"parametric": {"drag_squash": "while dragging the runtime holds DRAG and may scale the stretch by the "
                                              "pointer speed: sq = 1 + clamp(|v| * k, 0, 0.10)"},
                "note": "Picked up: a jelly stretch; held at DRAG while the pointer moves."}})
    C.append({"name": "I02_ReleaseRebound", "kind": "interaction", "keys": [
        (1, DRAG), (4, P(E(wide=0.3), M(roundo=0.3), sq=0.86, oL=(0, -4), oR=(0, -4))),
        (9, P(E(happy=0.4), M(smile=0.6), sq=1.08, oL=(0, 6), oR=(0, 6))),
        (14, P(E(happy=0.3), M(smile=0.6), sq=0.95)), (18, P(M(smile=0.5), sq=1.02)), (21, P(sq=0.995)), (24, {})],
        "start_pose": "DRAG", "end_pose": "REST", "cues": [(4, "boing", None)],
        "egg": {"note": "Let go: squash, rebound and settle at REST."}})
    C.append({"name": "I03_HeadPat", "kind": "interaction", "keys": [
        (1, {}), (4, P(E(half=0.3), sq=0.97)),
        (8, P(E(happy=1.0), M(happysmile=0.8), sq=0.92, up=(5, 0, 0), lobe=2.0)),
        (14, P(E(happy=1.0), M(happysmile=0.8), sq=0.96, up=(2, -3, 0), lean=(0, -2, 0))),
        (20, P(E(happy=1.0), M(happysmile=0.8), sq=0.93, up=(5, 3, 0), lean=(0, 2, 0))),
        (26, P(E(happy=0.9), M(happysmile=0.7), sq=0.97, up=(2, 0, 0))),
        (32, P(E(happy=0.6), M(smile=0.8), sq=1.0)), (40, {})],
        "end_pose": "REST", "cues": [(8, "happy", None)],
        "egg": {"note": "A pat on the head: the head ducks into it with closed happy eyes, a small sway and a smile."}})
    return C


INTERACTIONS = [
    {"name": "drag", "clip": "I01_DragStretch", "then": "hold DRAG while dragging"},
    {"name": "release", "clip": "I02_ReleaseRebound"},
    {"name": "head_pat", "clip": "I03_HeadPat"},
    {"name": "wake_on_click", "clip": "A06_Wake", "note": "core clip, reused as is (start SLEEP, end REST)"},
]


# ---------------------------------------------------------------- EXP_Giggling fix

def fix_giggling(arm):
    """The KL-012 pose pressed the R paw under the chin (creases from the shoulder across the cheek). The giggle
    now lives in the face, a little squash and a head tilt; both paws rest loosely in front of the body."""
    old = bpy.data.actions.get("EXP_Giggling")
    if old is not None:
        bpy.data.actions.remove(old)
    spec = R.merge(R.eyes(happy=1.0), R.mouth(happysmile=0.7, wide=0.3), R.body(squash=0.97, upper=(0, 4, 3)),
                   R.lobes(-2), R.orbit(both=(8, 6)),
                   R.paws(both={"off": (0.02, 0.01, 0.0), "rot": (0, 12, 0)}))
    R.make_action(arm, "EXP_Giggling", [(1, spec)], kind="expression")


# ---------------------------------------------------------------- manifests

def sampled_track(keys, N):
    return CP.sample_track(keys, N, core.hermite)


def bounds_of(ch, N, extra=None):
    loc = np.array([core.root_loc(ch, i) for i in range(N)])
    xs, zs = loc[:, 0], loc[:, 2]
    out = {"vie_root_x_m": [round(float(xs.min()), 3), round(float(xs.max()), 3)],
           "vie_root_z_m": [round(float(zs.min()), 3), round(float(zs.max()), 3)],
           "vie_silhouette_x_m": [round(float(xs.min()) - VIE_HALF_W, 3), round(float(xs.max()) + VIE_HALF_W, 3)],
           "vie_silhouette_z_m": [round(float(zs.min()), 3), round(float(zs.max()) + VIE_H, 3)]}
    ok = (xs.min() >= SAFE["vie_root_x_m"][0] - 1e-6 and xs.max() <= SAFE["vie_root_x_m"][1] + 1e-6 and
          zs.min() >= SAFE["vie_root_z_m"][0] - 1e-6 and zs.max() <= SAFE["vie_root_z_m"][1] + 1e-6)
    out["within_safe_band"] = bool(ok)
    return out, loc


def per_frame(tr, chans, N):
    return [[round(float(tr[c][i]), 4) for c in chans] for i in range(N)]


def opacity_curve(keys, N):
    T = np.array([f for f, _ in keys], float)
    V = np.array([[v] for _, v in keys], float)
    return np.clip(core.hermite(T, V, np.arange(1, N + 1, dtype=float))[:, 0], 0.0, 1.0)


def egg_manifest(clip, N, ch, contacts):
    m = core.manifest(clip, N, ch, contacts)
    egg = clip.get("egg", {})
    m["kind"] = clip["kind"]
    m["note"] = egg.get("note", "")
    bnd, loc = bounds_of(ch, N)
    m["safe_area"] = dict(bnd, required={
        "vie_root_band_m": SAFE, "units": "metres in Vie's root space; Vie is 0.955 m tall; +X screen right, +Z up",
        "rule": "play only when the whole silhouette box (plus companions) is free of app content and inside the "
                "window; the canvas never takes pointer events; never over a popup, a button or the cursor"})
    if "safe_area_extra" in egg:
        m["safe_area"]["extra"] = egg["safe_area_extra"]
    m["interrupt"] = {
        "any_frame": True,
        "to": "REST (cross-fade 0.2-0.3 s); companions and FX are hidden at once and disposed",
        "priority": "important notification > current pending state > opening/wake > user interaction > idle > "
                    "Easter Egg (VIE_ANIMATIONS.md): any of the first five cuts an egg at once",
        "reduced_motion": "eggs do not play; interaction clips fall back to a single held pose",
        "3d_off": "no egg, no companion GLB is loaded",
    }
    m["sound_cues"] = [{"frame": c["frame"], "time_s": c["time_s"], "cue": c["cue"]} for c in m["cues"]]
    m["effects"] = []
    m["assets"] = [{"glb": "assets/vie/export/CH_Vie_anim.glb", "animation": clip["name"], "role": "vie"}]
    m["sync"] = None
    if "companion" in egg:
        cp = egg["companion"]
        tr = sampled_track(cp["track"], N)
        m["assets"].append({"glb": cp["glb"], "node": cp["node"], "animation": cp["animation"], "role": cp["kind"],
                            "load": "on demand when the egg starts; dispose when it ends or is interrupted"})
        m["sync"] = {"shared_timeline": True, "frames": N,
                     "rule": "start Vie's clip and the companion's animation on the same frame and advance both with "
                             "the same delta; both end on frame %d" % N}
        xs = tr["x"]
        m["safe_area"]["companion_x_m"] = [round(float(xs.min()), 3), round(float(xs.max()), 3)]
        m["safe_area"]["companion_z_m"] = [round(float(tr["z"].min()), 3), round(float(tr["z"].max()) + 0.3, 3)]
        gap = np.abs(xs - loc[:, 0])
        vis = np.abs(xs) < 1.6
        m["safe_area"]["min_ground_gap_m"] = round(float(gap[vis].min()), 3) if vis.any() else None
        m["effects"].append({"name": cp["kind"], "frames": cp["frames"],
                             "time_s": [round((cp["frames"][0] - 1) / FPS, 3), round((cp["frames"][1] - 1) / FPS, 3)]})
    if "fx" in egg:
        fx = egg["fx"]
        tr = sampled_track(fx["track"], N)
        a = {"glb": fx["glb"], "node": fx["node"], "role": fx["kind"]}
        if fx["animation"]:
            a["animation"] = fx["animation"]
        m["assets"].append(a)
        e = {"name": fx["kind"], "frames": fx["frames"],
             "time_s": [round((fx["frames"][0] - 1) / FPS, 3), round((fx["frames"][1] - 1) / FPS, 3)],
             "track_axes": "blender (x, y, z), Vie root space; three.js = (x, z, -y)",
             "track_per_frame": {"channels": ["x", "y", "z", "scale", "spin_deg_about_view_axis"],
                                 "values": per_frame(tr, ["x", "y", "z", "scale", "spin"], N)}}
        if "fade" in fx:
            e["opacity"] = [round(float(v), 4) for v in opacity_curve(
                [(1, 1.0)] + [tuple(p) for p in fx["fade"]] + [(N, 0.0)], N)]
        if "note" in fx:
            e["note"] = fx["note"]
        m["effects"].append(e)
        m["sync"] = {"shared_timeline": True, "frames": N, "rule": "the FX follows Vie's clip time"}
    if "opacity" in egg:
        op = opacity_curve(egg["opacity"], N)
        m["effects"].append({"name": "vie_opacity", "keys": [[f, v] for f, v in egg["opacity"]],
                             "per_frame": [round(float(v), 4) for v in op],
                             "rule": "multiply Vie's material opacity; depth write off below 1"})
    if "parametric" in egg:
        m["parametric"] = egg["parametric"]
    return m


# ---------------------------------------------------------------- GLB export (companions, heart)

def export_glb(path, objs):
    for o in objs:
        o.select_set(True)
    if os.path.exists(path):
        os.remove(path)
    # SCENE mode + no per-object split: one glTF animation named after the scene (= the egg clip), which is
    # what the manifest's "animation" names and what plays on Vie's timeline (5.x splits per object by default).
    # slide_to_zero: scene frame 1 lands on t = 0, like Vie's clips, so both mixers share one clock
    kw = dict(filepath=path, export_format="GLB", use_selection=True, export_yup=True, export_animations=True,
              export_animation_mode="SCENE", export_anim_scene_split_object=False, export_force_sampling=True,
              export_frame_step=1, export_anim_slide_to_zero=True, export_cameras=False, export_lights=False,
              export_extras=False)
    try:
        bpy.ops.export_scene.gltf(optimize_animation_size=True, **kw)
    except TypeError:
        try:
            bpy.ops.export_scene.gltf(export_optimize_animation_size=True, **kw)
        except TypeError:
            bpy.ops.export_scene.gltf(**kw)


def export_companion(path, kind, scene_name, N, keys, vie_loc, seed=0):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.name = scene_name
    sc.render.fps = FPS
    sc.frame_start, sc.frame_end = 1, N
    c = CP.BUILDERS[kind](sc.collection)
    tr = sampled_track(keys, N)
    if kind == "heart":
        CP.animate_heart(c, tr, N)
    else:
        CP.animate(c, tr, N, vie_loc, seed)
    objs = CP.all_objects(c)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    export_glb(path, objs)
    info = {"glb": "assets/vie/export/" + os.path.basename(path),
            "bytes": os.path.getsize(path), "tris": CP.tris(objs), "draw_calls": CP.draw_calls(c),
            "objects": len(objs), "materials": len({m.name for o in objs if o.type == "MESH" for m in o.data.materials}),
            "animation": scene_name, "frames": N}
    log("%-9s %s %d bytes, %d tris, %d draw calls" % (kind, os.path.basename(path), info["bytes"], info["tris"],
                                                     info["draw_calls"]))
    return info


# ---------------------------------------------------------------- main

def main(a):
    blend = os.path.abspath(a.blend)
    for bad in ("CH_Vie_master.blend", "CH_Vie_rig.blend"):
        if os.path.basename(blend) == bad:
            raise RuntimeError("refusing to write over " + bad)
    arm = core.prepare(blend)
    scene = bpy.context.scene

    for act in list(bpy.data.actions):
        if EGG_RE.match(act.name):
            bpy.data.actions.remove(act)
    fix_giggling(arm)

    os.makedirs(a.manifests, exist_ok=True)
    eg_index, in_index, exports = [], [], []
    for clip in eggs():
        act, N, ch, contacts = core.write_clip(arm, clip, scene)
        man = egg_manifest(clip, N, ch, contacts)
        with open(os.path.join(a.manifests, clip["name"] + ".json"), "w", encoding="utf-8") as f:
            json.dump(man, f, indent=2, ensure_ascii=False)
        row = {k: man[k] for k in ("clip", "frames", "duration_s", "kind", "start_pose", "end_pose")}
        row["assets"] = [x["glb"] for x in man["assets"][1:]]
        (eg_index if clip["kind"] == "easter_egg" else in_index).append(row)
        egg = clip.get("egg", {})
        vie_loc = np.array([core.root_loc(ch, i) for i in range(N)])
        if "companion" in egg:
            cp = egg["companion"]
            exports.append((cp["glb"], cp["kind"], clip["name"], N, cp["track"], vie_loc, cp.get("seed", 0)))
        if "fx" in egg and egg["fx"]["kind"] == "heart":
            exports.append((egg["fx"]["glb"], "heart", clip["name"], N, egg["fx"]["track"], vie_loc, 0))
        sb = man["safe_area"]
        log("%-22s %3d frames %.2f s  root x %s z %s  safe %s" % (clip["name"], N, man["duration_s"],
                                                                 sb["vie_root_x_m"], sb["vie_root_z_m"],
                                                                 sb["within_safe_band"]))

    idx_path = os.path.join(a.manifests, "index.json")
    with open(idx_path, encoding="utf-8") as f:
        index = json.load(f)
    index["clips"] = [c for c in index["clips"] if not EGG_RE.match(c["clip"])]
    index["easter_eggs"] = eg_index
    index["interactions"] = in_index + [dict(i) for i in INTERACTIONS]

    arm.animation_data.action = bpy.data.actions["REST"]
    R.set_pose(arm, {})
    scene.frame_start, scene.frame_end = 1, 2
    scene.frame_set(1)
    if os.path.exists(blend):
        os.remove(blend)
    bpy.ops.wm.save_as_mainfile(filepath=blend, compress=True, relative_remap=True)
    if os.path.exists(blend + "1"):
        os.remove(blend + "1")
    log("saved", blend, "actions:", len(bpy.data.actions))

    assets = []
    if not a.skip_glb:
        for glb, kind, name, N, keys, vie_loc, seed in exports:
            assets.append(export_companion(os.path.join(a.export, os.path.basename(glb)), kind, name, N, keys,
                                           vie_loc, seed))
    else:
        assets = index.get("assets", [])
    assets.append({"glb": "assets/vie/export/FX_Stars.glb", "note": "A03 stars; E08 reuses node FX_Star_2 (unchanged)"})
    index["assets"] = assets
    with open(idx_path, "w", encoding="utf-8") as f:
        json.dump(index, f, indent=2, ensure_ascii=False)
    log("index", idx_path)


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser()
    p.add_argument("--blend", default=os.path.join(ASSET_DIR, "CH_Vie_anim.blend"))
    p.add_argument("--manifests", default=os.path.join(ASSET_DIR, "anim", "manifests"))
    p.add_argument("--export", default=os.path.join(ASSET_DIR, "export"))
    p.add_argument("--skip-glb", action="store_true")
    main(p.parse_args(argv))
