"""KL-014D: Vie core production animations on the existing V5 rig.

Headless:
  blender --background --factory-startup --offline-mode --python vie_anim_core.py -- \
      [--rig ../CH_Vie_rig.blend] [--out ../CH_Vie_anim.blend] [--manifests ../anim/manifests] \
      [--fx-glb ../export/FX_Stars.glb]

Opens CH_Vie_rig.blend as input only (never the master, never saved over), drops the rig-check actions
(POSE_/DEFORM_/MOTION_), keeps REST and EXP_*, and writes the production clips, keyed on every frame:

  A01_WakeUp, A02_NotificationPull_In/_Hold/_Out, A03_Celebration, A04_Thinking_In/_Hold/_Out,
  A05_Depleted, A06_Sleep_In/_Sleep_Breath/_Wake, A07_Idle_Blink/_Float/_Tilt/_Paw/_Look, R01_ReadyToReview

Clips are written as channel keys (body squash, lean, root motion, shoulder orbits, paw ball targets, face
props) and sampled per frame with a monotone cubic; secondary parts follow later than the body (per channel
lag), and the lower lobes spread from the squash a little after it. A paw target is the centre of the paw
ball, blended with the forward-kinematic paw by a weight, so a paw leaves and returns to the body without a
jump and the arm is never stretched past what the target needs.

Rig changes: none. The rig file is input only; every fix of KL-014D is in the motion (targets, waypoints,
stretch limits).
"""
import argparse
import importlib.util
import json
import math
import os
import sys

import bpy
import numpy as np
from mathutils import Matrix, Vector

HERE = os.path.dirname(os.path.abspath(__file__))
ASSET_DIR = os.path.dirname(HERE)


def load_mod(name):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, name + ".py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


R = load_mod("vie_rig")
RR = load_mod("vie_rig_render")
FPS = 30


def log(*a):
    print("[vie_anim_core]", *a, flush=True)


# ---------------------------------------------------------------- panel (A02 test stand-in)

PANEL_HW = 1.40          # half width (m): 2.8 m = 381 px at the popup scale below
PANEL_T = 0.04           # thickness
PANEL_ZB = -0.02         # bottom
PANEL_ZT = 0.90          # top (popup height 124 px)
PANEL_YB = 0.02          # back face; the panel stands at paw depth beside Vie (front face y = PANEL_YB - PANEL_T)
PANEL_YF = PANEL_YB - PANEL_T
POPUP_M_PER_PX = 0.00735  # Vie height 0.955 m = 130 px next to a 372 x 124 px popup
SCREEN_EDGE_X = 3.45     # right screen edge in the A02 review frame
PANEL_REST_EDGE = 0.60   # left (leading) edge of the panel when it has arrived (Vie's root at x 0)
GRIP_DIR = (0.0, 1.0, 0.0)  # the gripping paw closes onto the panel's front face (towards +Y, the camera is at -Y)


def panel_tuple(edge):
    return (edge + PANEL_HW, PANEL_YB, PANEL_ZT)


# ---------------------------------------------------------------- paw ball targets

BALL_OFF = 0.08          # paw ball centre, along the arm, from the paw head
BALL_REST = {}           # rest ball centre per side (armature space)
ORIG_PAW_TARGET = R.paw_target


def frame_matrix(arm, spec, name):
    pbs = arm.pose.bones
    if name == "panel":
        return Matrix.Translation((spec["_edge"], 0.0, 0.0))
    pb = pbs[name]
    return R.pose_matrix(pb) @ pb.bone.matrix_local.inverted()


def paw_target_ball(arm, spec, s, p):
    """p = {"ball", "w", "bf", "face", "rot"}: the paw ball goes to `ball` (in frame `bf`) with weight w,
    from the forward-kinematic paw (rest paw carried by the shoulder orbit). The pads turn from their FK
    direction towards `face` by the same weight. w = 0 gives exactly the FK paw."""
    if "ball" not in p:
        return ORIG_PAW_TARGET(arm, spec, s, p)
    pbs = arm.pose.bones
    sh, mid = pbs["DEF-shoulder." + s], pbs["DEF-body_mid"]
    fm_mid = R.pose_matrix(mid) @ mid.bone.matrix_local.inverted()
    fwd, up = spec["orbit"].get(s, (0, 0))
    q = R.orbit_rot(s, fwd, up).to_matrix()
    pivot = sh.bone.head_local
    fk = fm_mid @ (pivot + q @ (BALL_REST[s] - pivot))
    m3 = fm_mid.to_3x3().normalized()
    f_fk = (m3 @ (q @ R.PAD_DIR[s])).normalized()
    w = float(p["w"])
    if w > 1e-6:
        fm = frame_matrix(arm, spec, p["bf"])
        B = fk.lerp(fm @ Vector(p["ball"]), w)
        f_t = (fm.to_3x3().normalized() @ Vector(p["face"])).normalized()
        f = f_fk.lerp(f_t, w)
        f = f.normalized() if f.length > 1e-6 else f_t
    else:
        B, f = fk, f_fk
    head = R.pose_matrix(sh) @ sh.bone.matrix_local.inverted() @ arm.data.bones["DEF-arm." + s].head_local
    at = B - BALL_OFF * (B - head).normalized()
    return ORIG_PAW_TARGET(arm, spec, s, {"at": tuple(fm_mid.inverted() @ at), "face": tuple(m3.inverted() @ f),
                                          "rot": tuple(p.get("rot", (0, 0, 0))), "frame": "DEF-body_mid"})


def paw_world_points(arm, s):
    paw = arm.pose.bones["DEF-paw." + s]
    m = np.array(R.pose_matrix(paw) @ paw.bone.matrix_local.inverted())
    return (np.array(paw.bone.head_local) + R.PAW_PTS[s]) @ m[:3, :3].T + m[:3, 3]


def grip_contact(arm, spec, s, grip):
    """Move the paw along GRIP_DIR (onto the panel's front face, in view) so its pads close the gap to 2 mm at
    grip 1. Only the paw moves; the arm follows through its stretch constraint."""
    if grip <= 1e-4:
        return
    pbs = arm.pose.bones
    sh, paw = pbs["DEF-shoulder." + s], pbs["DEF-paw." + s]
    box = R.panel_box(spec["panel"])
    to_basis = paw.bone.matrix_local.inverted() @ sh.bone.matrix_local @ R.pose_matrix(sh).inverted()
    target = to_basis.inverted() @ paw.matrix_basis
    sd0 = float(R.box_sdf(paw_world_points(arm, s), box).min())
    goal = sd0 - (sd0 - 0.002) * grip
    for _ in range(5):
        sd = float(R.box_sdf(paw_world_points(arm, s), box).min())
        if abs(sd - goal) < 2e-4:
            break
        target = Matrix.Translation(Vector(GRIP_DIR) * (sd - goal)) @ target
        paw.matrix_basis = to_basis @ target


# ---------------------------------------------------------------- channels

DEFAULT = {"sq": 1.0, "lean": (0, 0, 0), "mid": (0, 0, 0), "up": (0, 0, 0), "loc": (0, 0, 0), "rot": (0, 0, 0),
           "lobe": 0.0, "oL": (0, 0), "oR": (0, 0), "wL": 0.0, "wR": 0.0, "rL": (0, 0, 0), "rR": (0, 0, 0),
           "grip": 0.0, "goff": 0.36}
HOLD_NEAREST = ("pL", "pR", "fL", "fR", "edge")
LAG = {"sq": 0, "lean": 0, "loc": 0, "rot": 0, "mid": 1, "up": 2, "lobe": 2, "oL": 1, "oR": 1,
       "pL": 2, "pR": 2, "wL": 2, "wR": 2, "fL": 2, "fR": 2, "rL": 2, "rR": 2, "grip": 0, "edge": 0, "goff": 1}


def lag_of(ch, over):
    if ch in over:
        return over[ch]
    if ch.startswith("mouth_"):
        return over.get("mouth", 1)
    if ch.startswith("eye_"):
        return over.get("eye", 0)
    return LAG[ch]


def E(**kw):
    """Eye props: E(blink=1) both eyes, E(L_wide=.4) one."""
    return R.eyes(**kw)["props"]


def M(**kw):
    return R.mouth(**kw)["props"]


def P(*parts, **ch):
    out = {}
    for p in parts:
        out.update(p)
    out.update(ch)
    return out


def mirror(v):
    return (-v[0], v[1], v[2])


def mirror_rot(v):
    return (v[0], -v[1], -v[2])


def hermite(T, V, frames):
    """Monotone cubic through (T, V) per column, flat at holds and turning points (as vie_rig.dense)."""
    n = len(T)
    m = np.zeros_like(V)
    for i in range(1, n - 1):
        a, b = V[i] - V[i - 1], V[i + 1] - V[i]
        m[i] = np.where(a * b > 0, (V[i + 1] - V[i - 1]) / (T[i + 1] - T[i - 1]), 0.0)
    out = np.empty((len(frames), V.shape[1]))
    for k, f in enumerate(frames):
        i = min(max(int(np.searchsorted(T, f, side="right")) - 1, 0), n - 2)
        h = T[i + 1] - T[i]
        u = min(max((f - T[i]) / h, 0.0), 1.0)
        h00, h10, h01, h11 = 2 * u**3 - 3 * u**2 + 1, u**3 - 2 * u**2 + u, -2 * u**3 + 3 * u**2, u**3 - u**2
        out[k] = h00 * V[i] + h10 * h * m[i] + h01 * V[i + 1] + h11 * h * m[i + 1]
    return out


def sample(clip):
    """Per-frame channel values of a clip: {channel: array (frames, dim)}."""
    keys = sorted(clip["keys"], key=lambda k: k[0])
    T = np.array([f for f, _ in keys], float)
    if T[0] != 1:
        raise ValueError("%s: first key must be frame 1" % clip["name"])
    N = int(T[-1])
    frames = np.arange(1, N + 1, dtype=float)
    chans = set().union(*[set(k) for _, k in keys]) | set(DEFAULT)
    for s in "LR":
        chans |= {"o" + s, "w" + s, "r" + s, "p" + s, "f" + s}
    out = {}
    for ch in sorted(chans):
        have = [i for i, (_, k) in enumerate(keys) if ch in k]
        if ch in HOLD_NEAREST:
            if not have:
                if ch == "edge":
                    continue
                s = ch[1]
                v0 = clip.get("ball_default", {}).get(s, tuple(BALL_REST_LOCAL[s])) if ch[0] == "p" else tuple(R.PAD_DIR[s])
                vals = [v0] * len(keys)
            else:
                vals = [keys[min(have, key=lambda j: (abs(T[j] - T[i]), j))][1][ch] for i in range(len(keys))]
        else:
            if ch.startswith(("eye_", "mouth_")):
                d = 0.0
            elif ch in DEFAULT:
                d = DEFAULT[ch]
            else:
                raise KeyError("%s: unknown channel %s" % (clip["name"], ch))
            vals = [k.get(ch, d) for _, k in keys]
        V = np.array([np.atleast_1d(np.array(v, float)) for v in vals])
        lag = lag_of(ch, clip.get("lag", {}))
        Tl = T.copy()
        if lag:
            n = len(T)
            for i in range(1, n - 1):
                Tl[i] = min(T[i] + lag, T[-1] - (n - 1 - i))
            for i in range(1, n - 1):
                Tl[i] = max(Tl[i], Tl[i - 1] + 1e-3)
        out[ch] = hermite(Tl, V, frames)
        if ch.startswith(("eye_", "mouth_")) or ch in ("wL", "wR", "grip"):
            out[ch] = np.clip(out[ch], 0.0, 1.0)
    return N, out


def root_loc(ch, i):
    """Root translation actually posed at sample i (the authored curve, or the grip-carried one)."""
    loc = np.array(ch["loc"][i], float)
    if "edge" in ch:
        # while the paw grips the panel, Vie travels with it: root x = panel edge - goff (one curve, so the arm
        # length never depends on two curves staying in step)
        gr = float(ch["grip"][i][0])
        loc[0] = (1 - gr) * loc[0] + gr * (float(ch["edge"][i][0]) - float(ch["goff"][i][0]))
    return loc


def spec_at(clip, ch, i):
    """vie_rig set_pose spec for sample index i."""
    g = lambda c: ch[c][i]
    sq = float(g("sq")[0])
    sq_lag = float(ch["sq"][max(i - 2, 0)][0])     # lobes follow the squash two frames later
    spread = float(np.clip(50.0 * (1.0 - sq_lag) + float(g("lobe")[0]), -7.0, 11.0))
    k = 1.0 / math.sqrt(sq)
    loc = root_loc(ch, i)
    bones = {"DEF-body": {"scale": (k, k, sq), "rot": tuple(g("lean"))}, "DEF-body_mid": {"rot": tuple(g("mid"))},
             "DEF-body_upper": {"rot": tuple(g("up"))}, "root": {"loc": tuple(loc), "rot": tuple(g("rot"))}}
    bones.update(R.lobes(spread)["bones"])
    props = {c: float(v[i][0]) for c, v in ch.items() if c.startswith(("eye_", "mouth_"))}
    spec = {"props": props, "bones": bones, "orbit": {s: tuple(g("o" + s)) for s in "LR"}, "paws": {}}
    if "edge" in ch:
        spec["_edge"] = float(g("edge")[0])
        spec["panel"] = panel_tuple(spec["_edge"])
    for s in "LR":
        spec["paws"][s] = {"ball": tuple(g("p" + s)), "w": float(g("w" + s)[0]), "bf": clip.get("bf", {}).get(s, MID),
                           "face": tuple(g("f" + s)), "rot": tuple(g("r" + s))}
    return spec


MID, UPPER, ROOT, PANEL = "DEF-body_mid", "DEF-body_upper", "root", "panel"
BALL_REST_LOCAL = {}


# ---------------------------------------------------------------- poses

def ball(x, y, z):
    return (x, y, z)


SLEEP = P(E(blink=1.0), M(closed=1.0), sq=0.94, mid=(5, 3, 0), up=(7, 4, 0), oL=(8, -8), oR=(8, -8),
          loc=(0, 0, -0.01), lobe=3.0, rL=(15, -25, 0), rR=(15, 25, 0))
# paw under the chin on the panel side: arm ~1.6x (was 2.1x) and no stretched crease from the shoulder to the eye;
# orbiting the shoulder further forward shortens the arm more but folds the shoulder root
THINK_BALL = (0.180, -0.490, 0.340)
THINK = P(E(look_up=0.6, look_right=0.4, half=0.15), M(closed=0.8, roundo=0.15), mid=(2, -3, 0), up=(4, -5, -3),
          oL=(40, 0), pL=THINK_BALL, wL=1.0, fL=(-0.25, 0.45, 0.85), sq=1.0)
DEPLETED = P(E(half=0.8, look_down=0.4), M(sad=0.25, roundo=0.3), sq=0.87, mid=(5, 3, 0), up=(7, 5, 4),
             loc=(0, 0, -0.06), lobe=3.0, oL=(4, -10), oR=(4, -10), rL=(10, -20, 0), rR=(10, 20, 0))


def clips():
    C = []

    # ------------------------------------------------ A07 idles: short, independent, start and end at REST
    C.append({"name": "A07_Idle_Blink", "kind": "idle", "keys": [
        (1, {}), (5, {}), (7, P(E(blink=1.0), sq=0.992)), (8, P(E(blink=1.0), sq=0.99)),
        (12, P(E(blink=0.1), sq=1.004)), (16, {})], "end_pose": "REST"})
    C.append({"name": "A07_Idle_Float", "kind": "idle", "keys": [
        (1, {}), (8, P(sq=0.975, lobe=0.5)), (20, P(sq=1.02, loc=(0, 0, 0.03), oL=(2, 6), oR=(2, 6))),
        (34, P(sq=1.015, loc=(0, 0, 0.03), oL=(2, 6), oR=(2, 6))), (46, P(sq=0.98, loc=(0, 0, 0.0))),
        (52, P(sq=1.01)), (60, {})], "end_pose": "REST"})
    C.append({"name": "A07_Idle_Tilt", "kind": "idle", "keys": [
        (1, {}), (6, P(mid=(0, -1, 0))), (18, P(E(look_left=0.4), mid=(0, 4, 0), up=(0, 7, 3), oL=(4, 4))),
        (32, P(E(look_left=0.4), mid=(0, 4, 0), up=(0, 7, 3), oL=(4, 4))), (44, P(mid=(0, -0.5, 0))), (48, {})],
        "end_pose": "REST"})
    C.append({"name": "A07_Idle_Paw", "kind": "idle", "keys": [
        (1, {}), (10, P(oL=(8, 10), rL=(0, 8, 0), up=(0, 0, 2))), (16, P(oL=(9, 12), rL=(0, -6, 0), up=(0, 0, 2))),
        (22, P(oL=(8, 10), rL=(0, 8, 0), up=(0, 0, 2))), (28, P(oL=(9, 11), rL=(0, -4, 0), up=(0, 0, 2))),
        (38, P(oL=(1, 1))), (45, {})], "end_pose": "REST"})
    C.append({"name": "A07_Idle_Look", "kind": "idle", "keys": [
        (1, {}), (10, P(E(look_left=0.8), up=(0, 0, 4))), (24, P(E(look_left=0.8), up=(0, 0, 4))),
        (27, P(E(look_left=0.8, blink=0.9), up=(0, 0, 2))), (30, P(E(look_right=0.2), up=(0, 0, 0))),
        (34, P(E(look_right=0.7), up=(0, 0, -4), mid=(0, -1, 0))),
        (44, P(E(look_right=0.7), up=(0, 0, -4), mid=(0, -1, 0))), (54, P(E(look_right=0.05))), (60, {})],
        "end_pose": "REST"})

    # ------------------------------------------------ A06 sleep / wake
    C.append({"name": "A06_Sleep_In", "kind": "entry", "keys": [
        (1, {}), (10, P(E(half=0.4), sq=0.99)), (20, P(E(half=0.7), M(closed=0.4), mid=(2, 1, 0), up=(2, 1, 0))),
        (28, P(E(half=0.7, blink=0.8), M(closed=0.5), mid=(2, 1, 0), up=(3, 1, 0), sq=0.98)),
        (34, P(E(half=0.8, blink=0.35), M(closed=0.6), mid=(3, 2, 0), up=(4, 2, 0), sq=0.975)),
        (40, P(E(half=0.8, blink=0.7), M(roundo=0.3, closed=0.4), mid=(3, 2, 0), up=(2, 2, 0), sq=0.985,
               oL=(4, -2), oR=(4, -2))),
        (50, P(SLEEP, sq=0.935)), (60, SLEEP)], "end_pose": "SLEEP", "cues": [(42, "sigh", None)]})
    C.append({"name": "A06_Sleep_Breath", "kind": "hold", "keys": [
        (1, SLEEP), (30, P(SLEEP, sq=0.955, loc=(0, 0, -0.006), up=(6, 4, 0))), (60, SLEEP)],
        "start_pose": "SLEEP", "end_pose": "SLEEP",
        "note": "one breath; the runtime holds SLEEP (0 FPS) and may replay this rarely, never as an endless loop"})
    C.append({"name": "A06_Wake", "kind": "oneshot", "keys": [
        (1, SLEEP), (3, P(SLEEP, sq=0.92)),
        (7, P(E(wide=1.0), M(roundo=0.7), sq=1.08, loc=(0, 0, 0.05), oL=(0, 14), oR=(0, 14), up=(-3, 0, 0))),
        (12, P(E(wide=0.55), M(roundo=0.4), sq=0.97, oL=(0, 4), oR=(0, 4))),
        (18, P(E(wide=0.3, look_left=0.3), M(roundo=0.2), sq=1.02, up=(0, 0, 3))),
        (24, P(E(wide=0.1, look_right=0.2), sq=1.0, up=(0, 0, -2))), (30, {})],
        "start_pose": "SLEEP", "end_pose": "REST", "cues": [(7, "startle", None)]})

    # ------------------------------------------------ A01 wake up
    # paws just under the outer eye corners and a little forward of the face: the closed lids are not pinched and
    # the crown does not crease (a further-forward shoulder orbit would shorten the arm but folds the shoulders)
    rubL = (0.330, -0.520, 0.570)
    rub_face = (-0.95, 0.25, 0.10)

    def rub(dx=0.0, dz=0.0, **extra):
        base = dict(mid=(3, 0, 0), up=(5, 0, 0), sq=0.98, oL=(38, 8), oR=(38, 8),
                    pL=(rubL[0] + dx, rubL[1], rubL[2] + dz), pR=mirror((rubL[0] + dx, rubL[1], rubL[2] - dz)),
                    wL=1.0, wR=1.0, fL=rub_face, fR=mirror(rub_face))
        base.update(extra)
        return P(E(blink=1.0), M(closed=0.4, wide=0.2), **base)
    yawn = P(E(blink=1.0), M(yawn=1.0), sq=1.07, mid=(-2, 0, 0), up=(-6, 0, 0), oL=(6, 14), oR=(6, 14))
    C.append({"name": "A01_WakeUp", "kind": "oneshot", "bf": {"L": UPPER, "R": UPPER}, "keys": [
        (1, SLEEP), (8, P(SLEEP, sq=0.95)),
        (13, P(SLEEP, E(blink=0.55, half=0.55), M(closed=0.6))),
        (17, P(E(blink=0.15, half=0.75), M(closed=0.4), sq=0.97, mid=(3, 1, 0), up=(4, 2, 0), oL=(10, 0), oR=(10, 0))),
        (20, P(E(blink=0.85, half=0.7), M(closed=0.4), sq=0.975, mid=(3, 1, 0), up=(4, 1, 0), oL=(14, 4), oR=(14, 4))),
        (23, P(E(blink=0.5, half=0.7), M(closed=0.4), sq=0.98, mid=(3, 0, 0), up=(4, 0, 0), oL=(28, 8), oR=(28, 8),
               pL=rubL, pR=mirror(rubL), wL=0.45, wR=0.45, fL=rub_face, fR=mirror(rub_face))),
        (27, rub()), (30, rub(0.006, 0.006, up=(5, 0, 1))), (33, rub(-0.002, -0.004, up=(5, 0, -1))),
        (36, rub(0.005, 0.005)), (39, rub()),
        (45, P(E(blink=0.3, half=0.6), M(closed=0.3), sq=0.98, mid=(3, 0, 0), up=(3, 0, 0), oL=(18, 10), oR=(18, 10),
               pL=rubL, pR=mirror(rubL), wL=0.15, wR=0.15)),
        (49, P(E(half=0.5), M(roundo=0.3), sq=0.965, oL=(4, 4), oR=(4, 4))),
        (55, yawn), (62, P(yawn, sq=1.075, up=(-7, 0, 0))),
        (67, P(E(half=0.45), M(closed=0.5, smile=0.2), sq=0.975, oL=(2, 2), oR=(2, 2))),
        (72, P(E(half=0.2), M(smile=0.5), sq=0.955, lobe=0.5)),
        (78, P(E(wide=0.2), M(happysmile=0.8), sq=1.04, loc=(0, 0, 0.05), oL=(6, 8), oR=(6, 8))),
        (84, P(E(wide=0.05), M(smile=0.7), sq=0.99, loc=(0, 0, 0.02))),
        (90, {})], "start_pose": "SLEEP", "end_pose": "REST",
        "cues": [(28, "rub", None), (52, "yawn", None), (76, "voice", "Hemen işe koyuluyorum, {nickname}!")]})

    # ------------------------------------------------ A02 notification pull
    # One paw grips: the arms are 0.74 m apart and reach ~0.19 m, so both paws cannot hold the same edge. The L paw
    # closes on the panel's FRONT face just inside the leading edge (purple on white, in view). Turning the root
    # (rot z < 0) brings Vie's panel-side shoulder forward, in front of the panel plane, so the body can stay close
    # to the edge with a short arm; the pulls turn further and lean back.
    gripB = (0.060, -0.080, 0.420)        # L paw ball, x from the leading edge: on the front face
    gripF = (0.0, 1.0, 0.0)               # pads press onto the panel
    gripH = (0.060, -0.130, 0.430)        # hover just in front of the grip: the paw meets and leaves the face square on
    waveB = (0.000, -0.120, 0.600)        # raised L paw clear of the body outline, pads to camera, before the panel
    waveF = (0.0, -1.0, 0.1)
    G = dict(pL=gripB, fL=gripF, wL=1.0, grip=1.0)
    def wv(dx, ry, **kw):
        return P(dict(oL=(14, 22), pL=(waveB[0] + dx, waveB[1], waveB[2]), fL=waveF, wL=1.0, rL=(0, ry, 0),
                      loc=(0.04, 0, 0), edge=PANEL_REST_EDGE), kw)
    antic = dict(rot=(0, 0, -12), lean=(0, 5, 0), up=(0, 6, 0), goff=0.53)
    # the pull turns further and leans back; the arch (up) stays small, it is what stretches the arm most
    tug = dict(rot=(0, 0, -18), lean=(0, -5, 0), mid=(0, -2, 0), up=(0, -6, 0), goff=0.48)
    effort = P(E(half=0.3, wide=0.3), M(closed=0.4, wide=0.4))
    hold = P(E(wide=0.15), M(smile=0.7), G, rot=(0, 0, -10), goff=0.52, loc=(0.05, 0, 0), edge=PANEL_REST_EDGE)
    a02_lag = {"pL": 0, "wL": 0, "fL": 0, "oL": 0, "rL": 0, "grip": 0, "goff": 0}
    C.append({"name": "A02_NotificationPull_In", "kind": "entry", "bf": {"L": PANEL, "R": MID}, "lag": a02_lag,
              "panel": True, "keys": [
        # behind the panel (root y 0.46 keeps the body behind its plane); the panel edges in from the screen edge
        (1, P(E(look_right=0.3), loc=(4.10, 0.46, 0), pL=gripB, fL=gripF, edge=SCREEN_EDGE_X)),
        (8, P(E(look_right=0.3), loc=(3.60, 0.46, 0), edge=2.95)),
        # curious peek: the head leans out past the leading edge, one eye first
        (13, P(E(wide=0.35, look_right=0.4), M(roundo=0.3), loc=(3.15, 0.46, 0), lean=(0, -17, 0), up=(0, -3, 4),
               edge=2.95)),
        (16, P(E(wide=0.3, look_right=0.5), M(roundo=0.25), loc=(3.13, 0.46, 0), lean=(0, -18, 0), up=(0, -4, 6),
               edge=2.95)),
        (17, P(E(wide=0.2, look_right=0.5, blink=0.9), M(roundo=0.2), loc=(3.13, 0.46, 0), lean=(0, -18, 0),
               up=(0, -4, 6), edge=2.95)),
        (19, P(E(wide=0.3, look_right=0.4), M(smile=0.3), loc=(3.12, 0.46, 0), lean=(0, -17, 0), up=(0, -4, 4),
               edge=2.95)),
        # out from behind, then forward beside the edge
        (23, P(E(look_left=0.3, wide=0.2), M(smile=0.3), loc=(2.34, 0.46, 0), lean=(0, -5, 0), sq=1.03, edge=2.95)),
        (26, P(E(look_left=0.4, wide=0.2), M(smile=0.2), loc=(2.33, 0.0, 0), rot=(0, 0, -6), sq=0.99, wL=0.3,
               oL=(22, 10), edge=2.95)),
        # the paw comes round in front of the panel, not through its edge
        (27, P(E(look_left=0.5, wide=0.1), M(smile=0.1), loc=(2.37, 0.0, 0), rot=(0, 0, -8), pL=gripH, wL=0.6,
               oL=(16, 8), edge=2.95)),
        # grip: the paw closes on the front face
        (29, P(E(look_left=0.5), M(closed=0.5), G, loc=(2.43, 0, 0), rot=(0, 0, -10), goff=0.52, edge=2.95)),
        # anticipation: gather, eyes narrow
        (32, P(E(half=0.3, look_left=0.4), M(closed=0.6), G, antic, sq=0.93, edge=2.95)),
        (34, P(E(half=0.35, look_left=0.3), M(closed=0.7), G, antic, sq=0.92, edge=2.95)),
        # tug 1: Vie leans back and strains while the heavy panel holds still, then it gives and slides
        (36, P(effort, G, tug, sq=1.04, edge=2.95)),
        (38, P(effort, G, tug, rot=(0, 0, -19), sq=1.02, edge=2.94)),
        (40, P(effort, G, tug, sq=1.04, edge=2.72)),
        (43, P(effort, G, tug, sq=1.03, edge=2.02)),
        # the sliding panel carries Vie forward a little
        (45, P(E(wide=0.3), M(roundo=0.3), G, rot=(0, 0, -12), lean=(0, 3, 0), goff=0.52, sq=0.97, edge=1.88)),
        # tug 2, bigger
        (47, P(E(half=0.35, look_left=0.3), M(closed=0.7), G, antic, lean=(0, 6, 0), sq=0.92, edge=1.85)),
        (49, P(effort, G, tug, sq=1.05, edge=1.85)),
        (51, P(effort, G, tug, rot=(0, 0, -19), sq=1.04, edge=1.55)),
        (54, P(effort, G, tug, sq=1.04, edge=0.75)),
        (56, P(E(wide=0.3), M(roundo=0.4), G, rot=(0, 0, -15), lean=(0, -3, 0), sq=1.04, goff=0.50, edge=0.52)),
        # the panel settles: squash and recoil
        (59, P(E(wide=0.1), M(smile=0.4), G, rot=(0, 0, -9), lean=(0, 3, 0), sq=0.91, goff=0.52, edge=0.64)),
        (62, P(E(wide=0.2), M(smile=0.6), G, rot=(0, 0, -6), sq=1.03, goff=0.53, loc=(0.04, 0, 0),
               edge=PANEL_REST_EDGE)),
        # release the paw, face the user and wave on "Heyyy"
        (64, P(E(wide=0.2), M(smile=0.7), pL=gripB, fL=gripF, wL=0.05, oL=(20, 10), loc=(0.02, 0, 0), sq=1.0,
               edge=PANEL_REST_EDGE)),
        (65, P(E(wide=0.2), M(smile=0.7), wv(0, 0, wL=0.05, oL=(20, 10), loc=(0.02, 0, 0)))),
        (68, P(E(wide=0.25), M(open=0.6, smile=0.4), wv(0.0, 15, up=(0, -3, -2), sq=1.03))),
        (71, P(E(wide=0.25), M(smile=0.7, open=0.3), wv(0.015, -15, up=(0, -3, -2)))),
        (74, P(E(wide=0.25), M(open=0.5, smile=0.4), wv(-0.030, 15, up=(0, -3, -2)))),
        (77, P(E(wide=0.2), M(smile=0.8, open=0.2), wv(0.015, -15, up=(0, -2, -1)))),
        (80, P(E(wide=0.2), M(smile=0.8), wv(-0.015, 8, wL=0.8))),
        (84, P(E(wide=0.15, blink=0.0), M(smile=0.7), wv(0, 0, wL=0.05, oL=(20, 10), loc=(0.02, 0, 0)))),
        (85, P(E(wide=0.15), M(smile=0.7), pL=gripH, fL=gripF, wL=0.05, oL=(20, 10), loc=(0.02, 0, 0),
               edge=PANEL_REST_EDGE)),
        (90, hold)], "end_pose": "A02_HOLD",
        "cues": [(36, "pull_start", None), (56, "panel_stop", None), (66, "voice", "Heyyy, sana bir soru varr!")]})
    C.append({"name": "A02_NotificationPull_Hold", "kind": "hold", "bf": {"L": PANEL, "R": MID}, "lag": a02_lag,
              "panel": True, "keys": [
        (1, hold), (9, P(hold, sq=1.015)), (14, P(hold, E(wide=0.15, blink=0.0))), (16, P(hold, E(blink=1.0))),
        (19, P(hold, E(wide=0.15, blink=0.0))), (22, P(hold, M(smile=0.75), sq=1.0)),
        (28, P(hold, sq=0.99)), (36, hold)],
        "start_pose": "A02_HOLD", "end_pose": "A02_HOLD"})
    C.append({"name": "A02_NotificationPull_Out", "kind": "exit", "bf": {"L": PANEL, "R": MID}, "lag": a02_lag,
              "panel": True, "keys": [
        (1, hold), (4, P(hold, E(look_left=0.5, wide=0.1), M(smile=0.5), sq=0.97)),
        # let go and slip back behind the panel's plane, then sideways out of sight behind it
        (7, P(E(look_left=0.5), M(smile=0.6), pL=gripH, fL=gripF, wL=0.3, oL=(26, 10), loc=(0.02, 0, 0), sq=1.02,
              edge=PANEL_REST_EDGE)),
        (10, P(E(look_left=0.5), M(smile=0.5), loc=(-0.02, 0.12, 0), lean=(0, 3, 0), sq=1.0, edge=PANEL_REST_EDGE)),
        (13, P(E(look_left=0.4, wide=0.1), M(smile=0.5), loc=(0.02, 0.46, 0), lean=(0, 7, 0), sq=1.03,
               edge=PANEL_REST_EDGE)),
        (19, P(E(look_left=0.3), M(smile=0.4), loc=(0.80, 0.46, 0), lean=(0, 9, 0), sq=1.03, edge=PANEL_REST_EDGE)),
        (24, P(E(look_left=0.2), M(smile=0.3), loc=(1.30, 0.46, 0), lean=(0, 4, 0), sq=1.0, edge=PANEL_REST_EDGE))],
        "start_pose": "A02_HOLD", "end_pose": "behind the panel (root x +1.30 m, y +0.46 m)",
        "note": "Vie ends hidden behind the panel; the runtime removes Vie with the popup or replays _In for the next"})

    # ------------------------------------------------ A03 celebration
    upL = (0.470, -0.160, 0.660)
    cheer = dict(pL=upL, pR=mirror(upL), wL=1.0, wR=1.0, fL=(0.1, -1.0, 0.3), fR=(-0.1, -1.0, 0.3))
    C.append({"name": "A03_Celebration", "kind": "oneshot", "keys": [
        (1, {}), (6, P(E(happy=0.6), M(smile=0.6), sq=0.88, loc=(0, 0, -0.005), oL=(0, -6), oR=(0, -6))),
        (10, P(E(happy=1.0), M(happysmile=1.0), sq=1.12, loc=(0, 0, 0.06), oL=(6, 26), oR=(6, 26), **cheer)),
        (20, P(E(happy=1.0), M(happysmile=1.0), sq=1.03, loc=(0, 0, 0.26), rot=(0, 0, 24), oL=(6, 26), oR=(6, 26),
               **cheer)),
        (26, P(E(happy=1.0), M(happysmile=1.0), sq=1.06, loc=(0, 0, 0.12), rot=(0, 0, -8), oL=(6, 22), oR=(6, 22),
               **cheer)),
        (30, P(E(happy=1.0), M(happysmile=1.0), sq=0.86, loc=(0, 0, 0.0), rot=(0, 0, -4), lobe=1.0, oL=(4, 10),
               oR=(4, 10), pL=upL, pR=mirror(upL), wL=0.4, wR=0.4)),
        (34, P(E(happy=1.0), M(happysmile=0.9, open=0.3), sq=1.05, rot=(0, 0, 0), oL=(4, 8), oR=(4, 8))),
        (38, P(E(happy=0.9), M(happysmile=0.8), sq=0.97)), (42, P(E(happy=0.8), M(smile=0.8), sq=1.0)),
        (50, P(E(happy=0.4), M(smile=0.5))), (60, {})], "end_pose": "REST",
        "cues": [(10, "hop", None), (14, "stars", None), (30, "land", None), (32, "voice", "Yup yup, bittiii!")],
        "fx": "FX_Stars (assets/vie/export/FX_Stars.glb), frames 14-40 of this clip"})

    # ------------------------------------------------ A04 thinking
    C.append({"name": "A04_Thinking_In", "kind": "entry", "bf": {"L": UPPER}, "keys": [
        (1, {}), (6, P(E(look_up=0.2), sq=0.98)),
        (11, P(E(look_up=0.4, look_right=0.2), M(closed=0.4), mid=(1, -2, 0), up=(2, -2, -1), oL=(30, 4),
               pL=(0.27, -0.52, 0.41), wL=0.4, fL=THINK["fL"])),
        (17, P(THINK, sq=1.01)), (22, THINK), (28, P(THINK, E(look_up=0.4, look_left=0.3, half=0.15))),
        (34, P(THINK, E(look_up=0.55, look_right=0.35, half=0.15))), (40, THINK)],
        "end_pose": "A04_THINK", "cues": [(20, "voice", "Hmm... Bir onay gerekiyor.")]})
    C.append({"name": "A04_Thinking_Hold", "kind": "hold", "bf": {"L": UPPER}, "keys": [
        (1, THINK), (8, THINK), (11, P(THINK, pL=(THINK_BALL[0], THINK_BALL[1], THINK_BALL[2] + 0.012))),
        (14, THINK), (20, P(THINK, E(look_up=0.45, look_left=0.25, half=0.15))), (26, THINK),
        (29, P(THINK, E(blink=1.0, look_up=0.6, look_right=0.4))), (32, THINK), (45, THINK)],
        "start_pose": "A04_THINK", "end_pose": "A04_THINK"})
    C.append({"name": "A04_Thinking_Out", "kind": "exit", "bf": {"L": UPPER}, "keys": [
        (1, THINK), (8, P(E(look_up=0.1), M(smile=0.3), mid=(1, -1, 0), up=(1, -1, 0), oL=(25, 0),
                          pL=(0.28, -0.52, 0.39), wL=0.35, fL=THINK["fL"])), (18, {})],
        "start_pose": "A04_THINK", "end_pose": "REST"})

    # ------------------------------------------------ A05 depleted
    C.append({"name": "A05_Depleted", "kind": "oneshot", "keys": [
        (1, {}), (8, P(E(half=0.2), M(roundo=0.2), sq=1.03, loc=(0, 0, 0.01), up=(-2, 0, 0))),
        (16, P(E(half=0.4), M(roundo=0.55), sq=0.98, loc=(0, 0, 0.0))),
        (26, P(E(half=0.6, look_down=0.2), M(roundo=0.35, sad=0.15), sq=0.92, loc=(0, 0, -0.025), mid=(3, 2, 0),
               up=(4, 3, 2), oL=(2, -6), oR=(2, -6))),
        (40, P(DEPLETED, sq=0.86)), (48, P(DEPLETED, sq=0.875)), (60, DEPLETED)],
        "end_pose": "A05_DEPLETED", "cues": [(16, "voice", "Pffff...")]})

    # ------------------------------------------------ R01 ready to review
    # the raised paw sits outside the body outline (as in A02) so its pink pads face the camera and the wave reads
    # the eyes stay open and bright (a friendly hello, not the closed-eye joy of A03); the paw swings about the elbow,
    # so it dips a little at each end of the arc
    waveL = (0.525, -0.120, 0.630)
    pointL = (0.530, -0.220, 0.470)
    wv = lambda dx, ry, tz: P(E(wide=0.1), M(smile=0.8), up=(0, -3, tz), oL=(14, 30),
                              pL=(waveL[0] + dx, waveL[1], waveL[2] - 0.4 * abs(dx)), wL=1.0, fL=(0.0, -1.0, 0.1),
                              rL=(0, ry, 0))
    C.append({"name": "R01_ReadyToReview", "kind": "entry", "keys": [
        (1, {}), (5, P(E(look_left=0.1), sq=0.98)), (10, P(E(wide=0.1), M(smile=0.8), sq=1.01, oL=(10, 14),
                                                         pL=waveL, wL=0.6, fL=(0.0, -1.0, 0.1))),
        (14, wv(0.030, 38, -3)), (18, wv(-0.030, -38, -1)), (22, wv(0.030, 38, -3)), (26, wv(-0.022, -24, -1)),
        (29, wv(0.0, 0, -2)),
        (33, P(E(look_left=0.6), M(smile=0.6), lean=(0, 3, 0), oL=(14, 6), pL=pointL, wL=1.0, fL=(0.6, -0.8, 0.0))),
        (37, P(E(look_left=0.55), M(smile=0.55), lean=(0, 3, 0), oL=(14, 6), pL=(pointL[0] + 0.01, pointL[1], pointL[2]),
               wL=1.0, fL=(0.6, -0.8, 0.0))),
        (42, P(E(look_left=0.3), M(smile=0.5), lean=(0, 2, 0), oL=(2, 2), pL=pointL, wL=0.0))],
        "end_pose": "R01_CALM (smile .5, eyes toward the notification side)",
        "cues": [(10, "voice", "Bir göz atar mısın, {nickname}?")]})
    return C


# ---------------------------------------------------------------- writing actions

def write_clip(arm, clip, scene):
    N, ch = sample(clip)
    act = bpy.data.actions.new(clip["name"])
    act.use_fake_user = True
    arm.animation_data.action = act
    contacts, panels = [], []
    for i in range(N):
        f = i + 1
        spec = pose_frame(arm, clip, ch, i)
        if "panel" in spec:
            grip = float(ch["grip"][i][0])
            panels.append((f, spec["panel"]))
            box = R.panel_box(spec["panel"])
            Pw = paw_world_points(arm, "L")
            d = R.box_sdf(Pw, box)
            near = Pw[d < 0.004]
            rec = {"frame": f, "grip": round(grip, 3), "paw_gap_m": round(float(d.min()), 4),
                   "panel_edge_x_m": round(spec["_edge"], 4)}
            if len(near) and grip > 0.5:
                c = near.mean(axis=0)
                rec["contact_m"] = [round(float(v), 4) for v in c]
                # panel-local: x from the leading (left) edge, z down from the top edge, in m and popup px
                lx, lz = float(c[0] - spec["_edge"]), float(PANEL_ZT - c[2])
                rec["contact_panel_px"] = [round(lx / POPUP_M_PER_PX, 1), round(lz / POPUP_M_PER_PX, 1)]
            contacts.append(rec)
        R.key_pose(arm, f)
    act.use_frame_range = True
    act.frame_start, act.frame_end = 1, N
    act["loop"] = False
    act["kind"] = clip["kind"]
    if panels:
        act["vie_panel"] = [float(v) for f, pn in panels for v in (f, *pn)]
        act["vie_panel_size"] = [PANEL_HW, PANEL_T, PANEL_ZB]
    for fr, cue, _ in clip.get("cues", []):
        act.pose_markers.new(cue).frame = fr
    return act, N, ch, contacts


def manifest(clip, N, ch, contacts):
    loc0, locN = root_loc(ch, 0), root_loc(ch, N - 1)
    m = {
        "clip": clip["name"], "frames": N, "fps": FPS, "duration_s": round((N - 1) / FPS, 3),
        "loop": False, "kind": clip["kind"],
        "start_pose": clip.get("start_pose", "REST"), "end_pose": clip.get("end_pose", "REST"),
        "root_motion_m": {"start": [round(float(v), 4) for v in loc0], "end": [round(float(v), 4) for v in locN]},
        "interrupt": "safe at any frame: fade to REST (or to the next clip) over 0.2-0.3 s; "
                     "critical notifications may cut idles at once",
        "cues": [{"frame": f, "time_s": round((f - 1) / FPS, 3), "cue": c, **({"line": l} if l else {})}
                 for f, c, l in clip.get("cues", [])],
        "audio": "none (timing markers only)",
    }
    for k in ("note", "fx"):
        if k in clip:
            m[k] = clip[k]
    if contacts:
        e = np.array([r["panel_edge_x_m"] for r in contacts])
        m["panel"] = {
            "size_m": {"width": 2 * PANEL_HW, "height": PANEL_ZT - PANEL_ZB, "thickness": PANEL_T},
            "back_face_y_m": PANEL_YB, "front_face_y_m": PANEL_YF, "grip_face": "front",
            "rest_edge_x_m": PANEL_REST_EDGE, "screen_edge_x_m": SCREEN_EDGE_X,
            "m_per_popup_px": POPUP_M_PER_PX,
            "timeline": [{"t": round(i / (len(e) - 1), 4), "frame": r["frame"],
                          "offset_norm": round(float((e[i] - PANEL_REST_EDGE) / (SCREEN_EDGE_X - PANEL_REST_EDGE)), 4),
                          "offset_px": round(float((e[i] - PANEL_REST_EDGE) / POPUP_M_PER_PX), 1)}
                         for i, r in enumerate(contacts)],
        }
        m["paw_contact"] = contacts
    return m


# ---------------------------------------------------------------- FX stars

# fill + rim per star: fills one step more saturated than the first pass; the darker rim (a slightly larger flat star
# just behind the body) keeps the shape readable on a light window, the lit fill keeps it readable on a dark one
STAR_COLORS = ("F49AB9", "B9A5F2", "FFD36E", "9BDBC2", "F49AB9")
STAR_RIMS = ("C9668C", "8670CF", "D99A2E", "55AE8D", "C9668C")
STAR_PATH = [  # (start offset, end offset) from Vie's root, metres; spin degrees
    ((0.10, -0.30, 0.75), (0.62, -0.32, 1.12), 160), ((-0.10, -0.30, 0.78), (-0.58, -0.30, 1.18), -140),
    ((0.05, -0.32, 0.90), (0.22, -0.36, 1.38), 120), ((-0.05, -0.30, 0.70), (-0.78, -0.26, 0.82), -170),
    ((0.08, -0.28, 0.65), (0.82, -0.24, 0.74), 150)]


def star_mat(col, emit):
    if ("FX_Star_" + col) in bpy.data.materials:
        return bpy.data.materials["FX_Star_" + col]
    mat = bpy.data.materials.new("FX_Star_" + col)
    if bpy.app.version < (5, 0, 0):
        mat.use_nodes = True
    rgb = tuple(int(col[i:i + 2], 16) / 255 for i in (0, 2, 4))
    lin = tuple(c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in rgb) + (1.0,)
    bsdf = next(nd for nd in mat.node_tree.nodes if nd.type == "BSDF_PRINCIPLED")
    bsdf.inputs["Base Color"].default_value = lin
    bsdf.inputs["Roughness"].default_value = 0.5
    bsdf.inputs["Emission Color"].default_value = lin
    bsdf.inputs["Emission Strength"].default_value = emit
    return mat


def star_mesh(name, size, col, rim):
    n, r0, r1, t = 5, size / 2, size / 2 * 0.48, size * 0.22
    ring = []
    for k in range(2 * n):
        a = math.pi / 2 + k * math.pi / n
        r = r0 if k % 2 == 0 else r1
        ring.append((r * math.cos(a), 0.0, r * math.sin(a)))
    V = [(x, -t / 2, z) for x, _, z in ring] + [(x, t / 2, z) for x, _, z in ring] + [(0, -t / 2 - t * 0.6, 0),
                                                                                    (0, t / 2 + t * 0.6, 0)]
    c0, c1, m = 4 * n, 4 * n + 1, 2 * n
    F = [(c0, (k + 1) % m, k) for k in range(m)] + [(c1, m + k, m + (k + 1) % m) for k in range(m)]
    F += [(k, (k + 1) % m, m + (k + 1) % m, m + k) for k in range(m)]
    # rim: a flat star 22 % larger (fatter inner points too), facing the camera, just behind the body
    yb, rs, base = t / 2 + 0.002, 1.22, len(V)
    for k, (x, _, z) in enumerate(ring):
        g = rs if k % 2 == 0 else rs * 1.12
        V.append((x * g, yb, z * g))
    V.append((0.0, yb, 0.0))
    rc = base + m
    n_body = len(F)
    F += [(rc, base + (k + 1) % m, base + k) for k in range(m)]
    me = bpy.data.meshes.new(name)
    me.from_pydata(V, [], F)
    me.validate()
    me.materials.append(star_mat(col, 0.6))
    me.materials.append(star_mat(rim, 0.0))
    for i, p in enumerate(me.polygons):
        p.use_smooth = False
        p.material_index = 0 if i < n_body else 1
    return me


def build_stars(coll, start=14):
    """Five small pastel stars (7-8 cm, each with a darker rim) bursting up and out from Vie's head, frames start..start+26.
    Object animation only; shared by the review renders and FX_Stars.glb."""
    root = bpy.data.objects.new("FX_Stars", None)
    coll.objects.link(root)
    obs = [root]
    for i, ((a, b, spin), col, rim) in enumerate(zip(STAR_PATH, STAR_COLORS, STAR_RIMS)):
        ob = bpy.data.objects.new("FX_Star_%d" % i, star_mesh("FX_Star_%d" % i, 0.07 + 0.01 * (i % 2), col, rim))
        coll.objects.link(ob)
        ob.parent = root
        f0 = start + (i % 3)
        keys = [(f0, a, 0.15, 0), (f0 + 4, None, 1.0, 0.3), (f0 + 18, None, 1.0, 0.85), (f0 + 26, b, 0.0, 1.0)]
        for f, pos, sc, u in keys:
            if pos is None:
                ease = 1 - (1 - u) ** 2
                pos = tuple(a[k] + (b[k] - a[k]) * ease for k in range(3))
            ob.location = pos
            ob.scale = (sc, sc, sc)
            ob.rotation_euler = (0, math.radians(spin * u), 0)
            ob.keyframe_insert("location", frame=f)
            ob.keyframe_insert("scale", frame=f)
            ob.keyframe_insert("rotation_euler", frame=f)
        if f0 > 1:
            ob.scale = (0, 0, 0)
            ob.keyframe_insert("scale", frame=f0 - 1)
        obs.append(ob)
    return obs


def export_stars(path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.name = "FX_Stars_A03"
    sc.render.fps = FPS
    sc.frame_start, sc.frame_end = 1, 60
    obs = build_stars(sc.collection)
    for o in obs:
        o.select_set(True)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    if os.path.exists(path):
        os.remove(path)
    bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", use_selection=True, export_yup=True,
                              export_animations=True, export_animation_mode="SCENE", export_force_sampling=True,
                              export_frame_step=1, export_anim_slide_to_zero=False, export_cameras=False,
                              export_lights=False, export_extras=False)
    log("FX stars", path, os.path.getsize(path), "bytes")


# ---------------------------------------------------------------- main

def prepare(rig):
    """Open the rig (input only) and recompute the rest data the paw targets need. Returns the armature."""
    bpy.ops.wm.open_mainfile(filepath=rig, load_ui=False)
    scene = bpy.context.scene
    scene.render.fps = FPS
    arm = bpy.data.objects["CH_Vie_Rig"]
    body = bpy.data.objects["CH_Vie_Body"]
    R.PANEL_SIZE = (PANEL_HW, PANEL_T, PANEL_ZB)

    # rest data the rig computed in its own build, recomputed from the rig file
    arm.animation_data.action = bpy.data.actions["REST"]
    R.set_pose(arm, {})
    bpy.context.view_layer.update()
    body_rest = R.world_coords(body)
    for s in "LR":
        pads = R.world_coords(bpy.data.objects["CH_Vie_PawPads." + s])
        head = np.array(arm.data.bones["DEF-paw." + s].head_local)
        vp = np.array(body["vie_paw_" + s])
        if np.linalg.norm(head - vp) > 1e-4:
            raise RuntimeError("paw head %s differs from vie_paw_%s" % (head, s))
        R.PAD_DIR[s] = (Vector(pads.mean(axis=0)) - Vector(vp)).normalized()
        rigid = body_rest[RR.group_weight(body, "DEF-paw." + s) > 0.98]
        R.PAW_PTS[s] = np.vstack([rigid, pads]) - vp
        ah = arm.data.bones["DEF-arm." + s].head_local
        BALL_REST[s] = Vector(vp) + BALL_OFF * (Vector(vp) - ah).normalized()
        BALL_REST_LOCAL[s] = tuple(BALL_REST[s])
        log("side %s: pad dir %s, %d rigid paw points, rest ball %s" % (s, tuple(round(v, 3) for v in R.PAD_DIR[s]),
                                                                       len(R.PAW_PTS[s]), tuple(round(v, 3) for v in BALL_REST[s])))
    R.paw_target = paw_target_ball
    return arm


def pose_frame(arm, clip, ch, i):
    """Pose sample i of a clip (with the A02 contact) and return its spec."""
    spec = spec_at(clip, ch, i)
    R.set_pose(arm, spec)
    if "panel" in spec:
        grip_contact(arm, spec, "L", float(ch["grip"][i][0]))
    return spec


def main(a):
    rig = os.path.abspath(a.rig)
    out = os.path.abspath(a.out)
    for bad in ("CH_Vie_master.blend", "CH_Vie_rig.blend"):
        if os.path.basename(out) == bad:
            raise RuntimeError("refusing to write over " + bad)
    arm = prepare(rig)
    scene = bpy.context.scene

    # keep REST and EXP_*, drop the rig-check actions
    for act in list(bpy.data.actions):
        if act.name.split("_")[0] in ("POSE", "DEFORM", "MOTION"):
            bpy.data.actions.remove(act)

    os.makedirs(a.manifests, exist_ok=True)
    index = []
    for clip in clips():
        if a.only and not any(clip["name"].startswith(o) for o in a.only.split(",")):
            continue
        act, N, ch, contacts = write_clip(arm, clip, scene)
        man = manifest(clip, N, ch, contacts)
        with open(os.path.join(a.manifests, clip["name"] + ".json"), "w", encoding="utf-8") as f:
            json.dump(man, f, indent=2, ensure_ascii=False)
        index.append({k: man[k] for k in ("clip", "frames", "duration_s", "kind", "start_pose", "end_pose")})
        log("%-28s %3d frames %.2f s" % (clip["name"], N, man["duration_s"]))
    with open(os.path.join(a.manifests, "index.json"), "w", encoding="utf-8") as f:
        json.dump({"fps": FPS, "glb": "assets/vie/export/CH_Vie_anim.glb", "clips": index}, f, indent=2,
                  ensure_ascii=False)

    arm.animation_data.action = bpy.data.actions["REST"]
    R.set_pose(arm, {})
    scene.frame_start, scene.frame_end = 1, 2
    scene.frame_set(1)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    if os.path.exists(out):
        os.remove(out)
    bpy.ops.wm.save_as_mainfile(filepath=out, compress=True, relative_remap=True)
    if os.path.exists(out + "1"):
        os.remove(out + "1")
    log("saved", out, "actions:", len(bpy.data.actions))
    if a.fx_glb:
        export_stars(os.path.abspath(a.fx_glb))


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser()
    p.add_argument("--rig", default=os.path.join(ASSET_DIR, "CH_Vie_rig.blend"))
    p.add_argument("--out", default=os.path.join(ASSET_DIR, "CH_Vie_anim.blend"))
    p.add_argument("--manifests", default=os.path.join(ASSET_DIR, "anim", "manifests"))
    p.add_argument("--fx-glb", default=os.path.join(ASSET_DIR, "export", "FX_Stars.glb"))
    p.add_argument("--only", default="")
    main(p.parse_args(argv))
