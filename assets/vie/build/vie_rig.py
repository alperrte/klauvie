"""
CH_Vie rig build (KL-014B). Reads the approved V5 master, never writes it, and writes CH_Vie_rig.blend.

  blender --background --factory-startup --offline-mode \
      --python assets/vie/build/vie_rig.py -- [--master PATH] [--out PATH] [--stats PATH]

Every run starts from the master on disk, so a rerun cannot duplicate the armature, shape keys,
drivers or actions. The model itself is built by vie_build.py; this script only adds:

  CH_Vie_Rig      armature: root, three body bones, four lobe bones, per side a shoulder orbit bone,
                  its half-rotation helper, a paw bone and a jelly arm bone that stretches from inside
                  the body to the paw (Stretch To with soft volume loss), so the paw can reach the
                  face and the other paw while the arm root stays a round tube
  weights         procedural, at most 4 influences, normalised; decals copy the skin under them
  shape keys      eyes (lens + sparkles merged into one mesh per eye) and mouth (mouth + tongue)
  drivers         every shape key is driven by a custom property on the root pose bone, so one
                  armature action carries bones and expressions (glTF: one clip, morph weights baked)
  actions         EXP_* (9 expressions), POSE_*, DEFORM_*, MOTION_* (rig tests, not production clips)

Body subdivision (level 1) is applied in the rig file only: the skinned mesh is the delivered one.
Conventions as the master: metres, Z up, Vie faces -Y, .L = +X (Vie's own left).
"""
import argparse
import importlib.util
import json
import math
import os
import sys

import bpy
import numpy as np
from mathutils import Euler, Matrix, Quaternion, Vector
from mathutils.bvhtree import BVHTree

HERE = os.path.dirname(os.path.abspath(__file__))
ASSET_DIR = os.path.dirname(HERE)


def load_build():
    spec = importlib.util.spec_from_file_location("vie_build", os.path.join(HERE, "vie_build.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


vb = load_build()
X, Y, Z = Vector((1, 0, 0)), Vector((0, 1, 0)), Vector((0, 0, 1))
SIDES = (("L", 1), ("R", -1))


def log(*a):
    print("[vie_rig]", *a)
    sys.stdout.flush()


def ss(e0, e1, x):
    """numpy smoothstep, e0 -> 0 and e1 -> 1 (either order)."""
    t = np.clip((x - e0) / (e1 - e0), 0.0, 1.0)
    return t * t * (3 - 2 * t)


# ---------------------------------------------------------------- rig constants (metres, after grounding)

BODY_HEADS = (0.0, 0.30, 0.50)   # DEF-body (pivot on the hem line), DEF-body_mid, DEF-body_upper
BODY_TOP = 0.955
BAND_BASE = (0.36, 0.18)         # weight of DEF-body: 0 above 0.36, 1 below 0.18
BAND_UP = (0.40, 0.58)           # weight of DEF-body_upper: 0 below 0.40, 1 above 0.58
LOBE_NAMES = {-44: "front.L", -136: "front.R", 52: "back.L", 126: "back.R"}
LOBE_FALLOFF = (1.45, 0.85)      # normalised ellipsoid distance from the lobe centre
LOBE_TOP = (0.30, 0.17)          # lobe weight fades out above this height
# shoulder orbit: the arm root slides over the body about a vertical axis through the body centre;
# the skin around it follows by the orbit fraction (half way through the DEF-shoulder_soft helper)
ORBIT_AHEAD = (0.15, 1.40)       # rad ahead of the arm root: full weight until, zero at
ORBIT_BEHIND = (0.25, 0.80)      # rad behind the arm root
ORBIT_UP = (0.06, 0.46, 0.30)    # m above the arm root: full until, zero at (behind/at the root, at the eyes)
ORBIT_DOWN = (0.10, 0.34)        # m below the arm root
# paw: height above the tangent plane at the arm root, along the arm normal. Above PAW_H[1] the paw is
# rigid (pads included); across the band the arm root blends linearly between skin and paw, so it
# stretches like a short tube instead of a cone. PAW_NEAR limits the band to the arm itself.
PAW_H = (0.012, 0.055)
PAW_NEAR = (0.175, 0.125)          # distance from the paw centre
# jelly arm: DEF-arm runs from inside the body (ARM_BACK under the arm root, along the arm normal) to the
# paw centre and stretches to the paw (Stretch To, baked on export). The arm root skin and the neck of
# the paw ride on it, so a far paw pulls a soft tube out of the body instead of sliding the whole side.
ARM_BACK = 0.07
ARM_H = (-0.085, -0.020)           # h: arm weight 0 below, full above (until the paw takes over)
ARM_NEAR = (0.40, 0.10)            # distance from the paw centre: arm weight zero beyond, full within
ARM_BULGE = 0.55                   # volume preservation of the stretch (1 = full, thinner when long)
ARM_SMOOTH = (30, 0.48)            # Laplacian passes over the weights within this distance of a paw centre
MIN_WEIGHT = 0.01
MAX_INFLUENCES = 4

# eyes: shape keys as alternative shape functions of the same decal (lens units: x * EYE_A, y * EYE_B)
LOOK_X, LOOK_Z = 0.035, 0.024    # gaze: lens centre offset on the face, metres
SINK = 0.006                     # hidden parts collapse to a point this far under the skin


def eye_keys(side_sign):
    def closed(x, y):            # u-shaped closed lid line: blink and sleep
        return 1.04 * x, -0.30 + 0.32 * x * x + 0.075 * y

    def half(x, y):              # upper lid lowered and drooping at the outer corner: tired, sleepy
        return x, (y if y < 0 else y * (0.16 - 0.12 * x * side_sign)) - 0.02

    def happy(x, y):             # ^ arc: joy
        return 1.02 * x, -0.12 + 0.40 * (1 - x * x) + 0.085 * y

    def wide(x, y):
        return 1.13 * x, 1.15 * y

    ident = lambda x, y: (x, y)
    # name: (shape, bulge factor, sparkle scale, dx, dz)
    return {
        "Blink": (closed, 0.10, 0.0, 0.0, 0.0),
        "HalfClosed": (half, 0.65, 0.75, 0.0, 0.0),
        "Happy": (happy, 0.15, 0.0, 0.0, 0.0),
        "Wide": (wide, 1.10, 1.10, 0.0, 0.0),
        "LookLeft": (ident, 1.0, 1.0, LOOK_X, 0.0),     # towards +X, Vie's own left
        "LookRight": (ident, 1.0, 1.0, -LOOK_X, 0.0),
        "LookUp": (ident, 1.0, 1.0, 0.0, LOOK_Z),
        "LookDown": (ident, 1.0, 1.0, 0.0, -LOOK_Z),
    }


def mouth_open(sa, sb, top, smile, dz):
    def f(x, y):
        yy = y if y < 0 else y * top
        return sa * x, sb * yy + smile * x * x + dz
    return f


def mouth_line(sa, c0, c2, thick):
    def f(x, y):
        return sa * x, c0 + c2 * x * x + thick * y
    return f


def mouth_keys():
    # name: (shape, tongue: None = hidden, else (scale of the tongue, centre y in disk units))
    return {
        "Neutral": (mouth_open(1, 1, vb.MOUTH_TOP_FLAT, vb.MOUTH_SMILE, 0), (1.0,)),
        "Smile": (mouth_open(1.20, 0.95, 0.25, 0.44, 0.0), (1.0,)),
        "HappySmile": (mouth_open(1.40, 1.32, 0.22, 0.52, -0.06), (1.15,)),
        "Open": (mouth_open(0.95, 1.45, 0.70, 0.12, -0.12), (1.0,)),
        "RoundO": (mouth_open(0.62, 0.82, 0.85, 0.0, -0.10), (0.75,)),
        "Wide": (mouth_open(1.45, 0.72, 0.45, 0.18, -0.04), (1.0,)),
        "Closed": (mouth_line(1.0, -0.24, 0.34, 0.09), None),
        "Sad": (mouth_line(0.82, 0.06, -0.34, 0.09), None),
        "Yawn": (mouth_open(1.0, 1.60, 0.92, 0.0, -0.75), (1.25,)),
    }


EYE_PROPS = {"Blink": "blink", "HalfClosed": "half", "Happy": "happy", "Wide": "wide",
             "LookLeft": "look_left", "LookRight": "look_right", "LookUp": "look_up", "LookDown": "look_down"}
MOUTH_PROPS = {k: "mouth_" + k.lower() for k in ("Neutral", "Smile", "HappySmile", "Open", "RoundO", "Wide",
                                                  "Closed", "Sad", "Yawn")}


def all_props():
    out = []
    for s, _ in SIDES:
        out += ["eye_%s_%s" % (s, p) for p in EYE_PROPS.values()]
    return out + list(MOUTH_PROPS.values())


# ---------------------------------------------------------------- geometry helpers

def world_coords(ob):
    mw = ob.matrix_world
    return np.array([(mw @ v.co)[:] for v in ob.data.vertices])


def decal_pts(bvh, center, a, b, n, lift, bulge=0.0, power=0.5, shape=None):
    me = vb.decal("_tmp", bvh, Vector(center), X, Z, Y, a, b, n, lift, bulge, power, shape=shape)
    P = np.array([v.co[:] for v in me.vertices])
    polys = [tuple(p.vertices) for p in me.polygons]
    bpy.data.meshes.remove(me)
    return P, polys


def bvh_pts(P, polys):
    return BVHTree.FromPolygons([Vector(p) for p in P], polys)


def hidden_point(bvh_body, x, z):
    loc, _ = vb.ray_hit(bvh_body, Vector((x, -1.0, z)), Y)
    return np.array((loc + Y * SINK)[:])


def join(active, others):
    with bpy.context.temp_override(active_object=active, object=active,
                                   selected_objects=[active] + others,
                                   selected_editable_objects=[active] + others):
        bpy.ops.object.join()
    return active


# ---------------------------------------------------------------- shape keys

def fit_inside(lens, hc, a, b, margin=0.004):
    """Keep a sparkle on a reshaped lens: slide it vertically, then shrink it if the lens is too thin.
    Leaves a sparkle that already fits untouched (so the basis rebuild stays exact)."""
    near = lens[np.abs(lens[:, 0] - hc[0]) < max(a, 0.01)]
    top, bot = near[:, 2].max() - margin, near[:, 2].min() + margin
    if top - bot < 2 * b:
        k = max((top - bot) / (2 * b), 0.25)
        a, b = a * k, b * k
    z = min(max(hc[2], bot + b), top - b)
    return (hc[0], hc[1], z), a, b


def build_eye_keys(eye, side_sign, bvh_body, cent):
    """eye: merged lens (169 verts) + sparkles (2 x 25). Returns {key: world coords}."""
    ex, ez = side_sign * vb.EYE_X, vb.EYE_Z

    def build(shape, bulge_k, hl_k, dx, dz):
        c = (ex + dx, -1.0, ez + dz)
        lens, polys = decal_pts(bvh_body, c, vb.EYE_A, vb.EYE_B, 12, vb.EYE_LIFT, vb.EYE_BULGE * bulge_k,
                                0.5, shape=shape)
        parts = []
        for hx, hz, ha, hb in (vb.HL_BIG, vb.HL_SMALL):
            u, v = shape(hx / vb.EYE_A, hz / vb.EYE_B)
            hc = (ex + dx + u * vb.EYE_A, -1.0, ez + dz + v * vb.EYE_B)
            if hl_k <= 0.0:
                parts.append(np.repeat(hidden_point(bvh_body, hc[0], hc[2])[None], 25, axis=0))
            else:
                hc, sa, sb = fit_inside(lens, hc, ha * hl_k, hb * hl_k)
                for _ in range(12):      # a slanted lid: shrink and lower until the sparkle lies on the lens
                    try:
                        hp, _ = decal_pts(bvh_pts(lens, polys), hc, sa, sb, 4, 0.0009, 0.0012, 0.5)
                        break
                    except RuntimeError:
                        sa, sb, hc = sa * 0.88, sb * 0.88, (hc[0], hc[1], hc[2] - 0.002)
                else:
                    raise RuntimeError("sparkle does not fit on the %s lens" % shape.__name__)
                parts.append(hp)
        return np.vstack([lens] + parts)

    ident = lambda x, y: (x, y)
    base = build(ident, 1.0, 1.0, 0.0, 0.0)
    err = float(np.abs(base - cent).max())
    log("%s rebuilt basis max error %.2e m" % (eye.name, err))
    if err > 1e-4:
        raise RuntimeError("eye rebuild does not match the master (%.2e)" % err)
    return {k: cent + (build(*spec) - base) for k, spec in eye_keys(side_sign).items()}


def build_mouth_keys(mouth, bvh_body, cent):
    """mouth: merged mouth (81 verts) + tongue (49 verts)."""
    A, B, mz = vb.MOUTH_A, vb.MOUTH_B, vb.MOUTH_Z

    def build(shape, tongue):
        mo, polys = decal_pts(bvh_body, (0.0, -1.0, mz), A, B, 8, 0.0012, shape=shape)
        u, v = shape(0.0, -0.55)
        tc = (u * A, -1.0, mz + v * B)
        if tongue is None:
            tg = np.repeat(hidden_point(bvh_body, tc[0], tc[2])[None], 49, axis=0)
        else:
            k = tongue[0]
            sa = abs(shape(1.0, 0.0)[0])
            sb = abs(shape(0.0, -1.0)[1] - shape(0.0, 0.0)[1])
            tg, _ = decal_pts(bvh_pts(mo, polys), tc, 0.50 * A * min(sa, 1.25) * k, 0.36 * B * min(sb, 1.6) * k,
                              6, 0.0007)
        return np.vstack([mo, tg])

    base = build(mouth_open(1, 1, vb.MOUTH_TOP_FLAT, vb.MOUTH_SMILE, 0), (1.0,))
    err = float(np.abs(base - cent).max())
    log("mouth rebuilt basis max error %.2e m" % err)
    if err > 1e-4:
        raise RuntimeError("mouth rebuild does not match the master (%.2e)" % err)
    return {k: cent + (build(*spec) - base) for k, spec in mouth_keys().items()}


def add_keys(ob, keys):
    inv = ob.matrix_world.inverted()
    ob.shape_key_add(name="Basis", from_mix=False)
    for name, P in keys.items():
        kb = ob.shape_key_add(name=name, from_mix=False)
        for i, p in enumerate(P):
            kb.data[i].co = inv @ Vector(p)
    ob.data.shape_keys.name = ob.name + "_Keys"


def drive(kb, arm_ob, prop):
    fc = kb.driver_add("value")
    for m in list(fc.modifiers):
        fc.modifiers.remove(m)
    d = fc.driver
    d.type = "AVERAGE"
    v = d.variables.new()
    v.name = "v"
    v.type = "SINGLE_PROP"
    v.targets[0].id_type = "OBJECT"
    v.targets[0].id = arm_ob
    v.targets[0].data_path = 'pose.bones["root"]["%s"]' % prop


# ---------------------------------------------------------------- armature

def lobe_centre(az, dist, zc, g):
    a = math.radians(az)
    return Vector((dist * math.cos(a), dist * math.sin(a), zc + g))


def build_armature(coll, body, g):
    ad = bpy.data.armatures.new("CH_Vie_Rig")
    ad.display_type = "OCTAHEDRAL"
    arm = bpy.data.objects.new("CH_Vie_Rig", ad)
    coll.objects.link(arm)
    arm.show_in_front = True
    bpy.context.view_layer.objects.active = arm
    bpy.ops.object.mode_set(mode="EDIT")
    eb = ad.edit_bones

    def bone(name, head, tail, parent=None, deform=True, roll=0.0):
        b = eb.new(name)
        b.head, b.tail, b.roll = Vector(head), Vector(tail), roll
        b.parent = eb[parent] if parent else None
        b.use_connect = False
        b.use_deform = deform
        b.inherit_scale = "FULL"    # glTF composes full TRS; any other mode would not survive export
        return b

    bone("root", (0, 0, 0), (0, -0.18, 0), deform=False)
    z0, z1, z2 = BODY_HEADS
    bone("DEF-body", (0, 0, z0), (0, 0, z1), "root")
    bone("DEF-body_mid", (0, 0, z1), (0, 0, z2), "DEF-body")
    bone("DEF-body_upper", (0, 0, z2), (0, 0, BODY_TOP), "DEF-body_mid")
    for az, dist, zc, rh, rv in vb.LOBES:
        c = lobe_centre(az, dist, zc, g)
        bone("DEF-lobe_" + LOBE_NAMES[az], (0.55 * c.x, 0.55 * c.y, 0.25), (1.12 * c.x, 1.12 * c.y, 0.03), "DEF-body")
    for s, sign in SIDES:
        root = Vector(body["vie_arm_root_" + s])
        paw = Vector(body["vie_paw_" + s])
        d = Vector(body["vie_arm_dir_" + s]).normalized()
        pivot = Vector((0.0, root.y, root.z))
        bone("DEF-shoulder." + s, pivot, pivot + Vector((sign * 0.22, 0, 0)), "DEF-body_mid")
        bone("DEF-shoulder_soft." + s, pivot, pivot + Vector((sign * 0.20, 0, 0)), "DEF-body_mid")
        bone("DEF-paw." + s, paw, paw + d * 0.12, "DEF-shoulder." + s)
        n = Vector(body["vie_arm_normal_" + s]).normalized()
        # no parent: the shoulder is applied by a Child Of constraint instead (see below)
        bone("DEF-arm." + s, root - n * ARM_BACK, paw)
    bpy.ops.object.mode_set(mode="OBJECT")

    for pb in arm.pose.bones:
        pb.rotation_mode = "QUATERNION"
    for s, _ in SIDES:
        c = arm.pose.bones["DEF-shoulder_soft." + s].constraints.new("COPY_ROTATION")
        c.name = "Half orbit"
        c.target, c.subtarget = arm, "DEF-shoulder." + s
        c.owner_space = c.target_space = "LOCAL"
        c.mix_mode = "REPLACE"
        c.influence = 0.5
        # Stretch To returns a clean rotation and scale in armature space. Under a squashed (non-uniformly
        # scaled) parent that matrix is a sheared local transform, which glTF's TRS cannot hold (up to
        # 13 mm off after export). So DEF-arm has no parent: Child Of with every channel on applies the
        # shoulder's full matrix (exactly what parenting did), and the stretch result is then the bone's
        # own armature-space TRS. Blender's deformation is unchanged.
        sh_rest = arm.data.bones["DEF-shoulder." + s].matrix_local
        c = arm.pose.bones["DEF-arm." + s].constraints.new("CHILD_OF")
        c.name = "Shoulder"
        c.target, c.subtarget = arm, "DEF-shoulder." + s
        c.inverse_matrix = sh_rest.inverted() @ arm.matrix_world.inverted()
        c.set_inverse_pending = False
        c = arm.pose.bones["DEF-arm." + s].constraints.new("STRETCH_TO")
        c.name = "Jelly stretch"
        c.target, c.subtarget = arm, "DEF-paw." + s
        c.rest_length = arm.data.bones["DEF-arm." + s].length
        c.volume = "VOLUME_XZX"
        c.bulge = ARM_BULGE
        c.keep_axis = "PLANE_X"

    root = arm.pose.bones["root"]
    for p in all_props():
        root[p] = 0.0
        root.id_properties_ui(p).update(min=0.0, max=1.0, soft_min=0.0, soft_max=1.0)
    return arm


# ---------------------------------------------------------------- weights

def body_weights(P, body, g):
    z = P[:, 2]
    w_base = ss(BAND_BASE[0], BAND_BASE[1], z)
    w_up = ss(BAND_UP[0], BAND_UP[1], z)
    W = {"DEF-body_mid": 1.0 - w_base - w_up, "DEF-body_upper": w_up}
    lobes = {}
    for az, dist, zc, rh, rv in vb.LOBES:
        c = np.array(lobe_centre(az, dist, zc, g)[:])
        dxy = np.hypot(P[:, 0] - c[0], P[:, 1] - c[1])
        q = np.sqrt((dxy / rh) ** 2 + ((z - c[2]) / rv) ** 2)
        lobes["DEF-lobe_" + LOBE_NAMES[az]] = ss(LOBE_FALLOFF[0], LOBE_FALLOFF[1], q) * ss(LOBE_TOP[0], LOBE_TOP[1], z)
    tot = sum(lobes.values())
    k = np.where(tot > 1.0, 1.0 / np.maximum(tot, 1e-9), 1.0)
    for n, w in lobes.items():
        W[n] = w_base * w * k
    W["DEF-body"] = w_base * (1.0 - tot * k)

    for s, _ in SIDES:
        root = np.array(body["vie_arm_root_" + s])
        paw = np.array(body["vie_paw_" + s])
        dP = np.linalg.norm(P - paw, axis=1)
        dR = np.linalg.norm(P - root, axis=1)
        n = np.array(body["vie_arm_normal_" + s])
        h = (P - root) @ (n / np.linalg.norm(n))
        t = np.clip((h - PAW_H[0]) / (PAW_H[1] - PAW_H[0]), 0.0, 1.0)     # linear: even stretch
        w_paw = t * ss(PAW_NEAR[0], PAW_NEAR[1], dP)
        w_arm = (1.0 - w_paw) * ss(ARM_H[0], ARM_H[1], h) * ss(ARM_NEAR[0], ARM_NEAR[1], dP)
        # orbit weight in the orbit's own frame: angle a about the vertical axis through the pivot
        # (positive = ahead, towards the face) and height dz over the root. Ahead of the root the
        # falloff is wide so a forward orbit compresses the skin without folding it (theta*|dw/da| < 1);
        # behind it the skin only stretches, so it can be shorter. Up/down limits keep the eyes still.
        sgn = 1.0 if s == "L" else -1.0
        a = np.arctan2(-(P[:, 1] - root[1]), sgn * P[:, 0])
        dz = P[:, 2] - root[2]
        w_ang = np.where(a >= 0, ss(ORBIT_AHEAD[1], ORBIT_AHEAD[0], a), ss(-ORBIT_BEHIND[1], -ORBIT_BEHIND[0], a))
        up_end = ORBIT_UP[1] + (ORBIT_UP[2] - ORBIT_UP[1]) * np.clip(a / 0.9, 0.0, 1.0)
        w_up = np.clip((up_end - dz) / (up_end - ORBIT_UP[0]), 0.0, 1.0)
        w_up = w_up * w_up * (3 - 2 * w_up)
        w_z = np.where(dz >= 0, w_up, ss(-ORBIT_DOWN[1], -ORBIT_DOWN[0], dz))
        orbit = w_ang * w_z
        rest = 1.0 - w_paw - w_arm
        w_sh = rest * np.clip(2 * orbit - 1, 0, 1)
        w_soft = rest * np.where(orbit >= 0.5, 2 - 2 * orbit, 2 * orbit)
        keep = rest * np.clip(1 - 2 * orbit, 0, 1)
        for n in list(W):
            W[n] = W[n] * keep
        W["DEF-paw." + s] = w_paw
        W["DEF-arm." + s] = w_arm
        W["DEF-shoulder." + s] = w_sh
        W["DEF-shoulder_soft." + s] = w_soft
    return W


def smooth_weights(W, P, polys, body):
    """Average every group's weights over mesh neighbours near the arms. Distance falloffs crossing an
    oblique surface give steep weight steps, which fold under a large arm rotation; this evens them
    out along the skin. Sums stay 1, and the eyes/face beyond ARM_SMOOTH[1] keep their weights."""
    iters, reach = ARM_SMOOTH
    if not iters:
        return W
    n = len(P)
    rows, cols = [], []
    for poly in polys:
        k = len(poly)
        for i in range(k):
            rows += [poly[i], poly[(i + 1) % k]]
            cols += [poly[(i + 1) % k], poly[i]]
    rows, cols = np.array(rows), np.array(cols)
    key = np.unique(rows * n + cols)
    rows, cols = key // n, key % n
    deg = np.bincount(rows, minlength=n).astype(float)
    near = np.zeros(n)
    for s, _ in SIDES:
        near = np.maximum(near, ss(reach, reach - 0.08, np.linalg.norm(P - np.array(body["vie_paw_" + s]), axis=1)))
    names = list(W)
    M = np.stack([np.asarray(W[k], dtype=float) * np.ones(n) for k in names], axis=1)
    for _ in range(iters):
        avg = np.zeros_like(M)
        np.add.at(avg, rows, M[cols])
        avg /= np.maximum(deg, 1)[:, None]
        M = M + (near * 0.5)[:, None] * (avg - M)
    return {k: M[:, j] for j, k in enumerate(names)}


def prune(W, n):
    names = list(W)
    M = np.stack([W[k] for k in names], axis=1)
    M[M < 0] = 0
    order = np.argsort(-M, axis=1)
    out = np.zeros_like(M)
    rows = np.arange(n)[:, None]
    top = order[:, :MAX_INFLUENCES]
    out[rows, top] = M[rows, top]
    out[out < MIN_WEIGHT] = 0
    out /= np.maximum(out.sum(axis=1, keepdims=True), 1e-9)
    out[out < MIN_WEIGHT] = 0
    out /= np.maximum(out.sum(axis=1, keepdims=True), 1e-9)
    return names, out


def write_groups(ob, names, M):
    ob.vertex_groups.clear()
    groups = {n: ob.vertex_groups.new(name=n) for n in names if M[:, names.index(n)].max() > 0}
    for i in range(M.shape[0]):
        for j in np.nonzero(M[i])[0]:
            groups[names[j]].add([i], float(M[i, j]), "REPLACE")


def interpolated_weights(Pq, body_P, body_polys, names, M_body):
    """Weights for points on (or above) the body: inverse-distance mix of the nearest face's corners."""
    bvh = BVHTree.FromPolygons([Vector(p) for p in body_P], body_polys)
    out = np.zeros((len(Pq), len(names)))
    for i, p in enumerate(Pq):
        loc, _, fi, _ = bvh.find_nearest(Vector(p))
        idx = body_polys[fi]
        d = np.linalg.norm(body_P[list(idx)] - np.array(loc[:]), axis=1)
        w = 1.0 / (d + 1e-5) ** 2
        out[i] = (M_body[list(idx)] * w[:, None]).sum(axis=0) / w.sum()
    return out


# ---------------------------------------------------------------- poses and actions

def bone_rot(pb, euler_deg):
    rb = pb.bone.matrix_local.to_quaternion()
    rw = Euler([math.radians(a) for a in euler_deg], "XYZ").to_quaternion()
    return rb.inverted() @ rw @ rb


def bone_scale(pb, s_world):
    m = pb.bone.matrix_local.to_3x3()
    return Vector([sum(abs(m.col[j][i]) * s_world[i] for i in range(3)) for j in range(3)])


def orbit_rot(side, fwd, up):
    sign = 1 if side == "L" else -1
    return (Quaternion(Z, math.radians(-sign * fwd)) @ Quaternion(Y, math.radians(-sign * up)))


def mirror_paw(p):
    out = dict(p)
    for k in ("at", "face"):
        if k in p:
            out[k] = (-p[k][0], p[k][1], p[k][2])
    if "rot" in p:
        out["rot"] = (p["rot"][0], -p["rot"][1], -p["rot"][2])
    return out


PAD_DIR = {}    # rest direction from the paw centre to the middle of its pads, per side (set in main)
PAW_PTS = {}    # rigid paw surface (pads + skin fully on DEF-paw) as rest offsets from the paw head (set in main)
# temporary review panel of the window poses (not part of the character): half width, thickness, bottom z.
# A spec's "panel" = (centre x, back face y, top z) in armature space; the back face is the side facing Vie.
PANEL_SIZE = (0.45, 0.03, -0.02)


def panel_box(panel):
    cx, yb, zt = panel
    hw, t, zb = PANEL_SIZE
    return np.array((cx - hw, yb - t, zb)), np.array((cx + hw, yb, zt))


def box_sdf(P, box):
    lo, hi = box
    q = np.abs(P - (lo + hi) / 2) - (hi - lo) / 2
    return np.linalg.norm(np.maximum(q, 0), axis=1) + np.minimum(q.max(axis=1), 0)


def contact_shift(P, d, box):
    """Distance t along d at which the point set P first touches the box (min signed distance 0). The panel is
    thin and only part of the paw lies over it, so the distance is not monotone along d: scan in 5 mm steps
    for the first touch, then refine by bisection inside that step."""
    ts = np.arange(-0.4, 0.4001, 0.005)
    if box_sdf(P + ts[0] * d, box).min() <= 0:
        raise ValueError("paw already inside the panel at the start of the contact search (d %s, box %s, paw %s..%s)"
                         % (d, box, P.min(axis=0), P.max(axis=0)))
    hit = next((k for k, t in enumerate(ts) if box_sdf(P + t * d, box).min() <= 0), None)
    if hit is None:
        raise ValueError("paw never touches the panel along the press direction (d %s, box %s, paw %s..%s)"
                         % (d, box, P.min(axis=0), P.max(axis=0)))
    lo, hi = ts[hit - 1], ts[hit]
    for _ in range(30):
        mid = (lo + hi) / 2
        if box_sdf(P + mid * d, box).min() > 0:
            lo = mid
        else:
            hi = mid
    return (lo + hi) / 2


def pose_matrix(pb):
    """Armature-space pose matrix from the bases alone (no depsgraph; every bone inherits fully and
    no constraint sits on a parent bone)."""
    m = pb.bone.matrix_local @ pb.matrix_basis
    if pb.parent:
        return pose_matrix(pb.parent) @ pb.parent.bone.matrix_local.inverted() @ m
    return m


def paw_target(arm, spec, s, p):
    """Armature-space matrix of a paw target.
    "off": (out, up, forward) from the orbited rest paw (v1 convention, carried by DEF-body_mid).
    "at":  point in the rest space of p["frame"] (default DEF-body_mid), so a paw on the eye follows the
           head. The paw turns so its root side faces the arm root (the jelly arm stays a straight tube);
           "face" (same frame) then rolls it about the arm so the pads face that way."""
    pbs = arm.pose.bones
    sh, paw = pbs["DEF-shoulder." + s], pbs["DEF-paw." + s]
    rest = paw.bone.matrix_local
    rw = Euler([math.radians(a) for a in p.get("rot", (0, 0, 0))], "XYZ").to_matrix().to_4x4()
    if "off" in p:
        fwd, up = spec.get("orbit", {}).get(s, (0, 0))
        q = orbit_rot(s, fwd, up).to_matrix()
        pivot = sh.bone.head_local
        o_out, o_up, o_fwd = p["off"]
        at = pivot + q @ (rest.translation - pivot) + q @ (o_out * rest.col[1].xyz + o_up * Z + o_fwd * Vector((0, -1, 0)))
        mid = pbs["DEF-body_mid"]
        return pose_matrix(mid) @ mid.bone.matrix_local.inverted() @ Matrix.Translation(at) @ rw @ q.to_4x4() @ rest.to_3x3().to_4x4()
    fr = pbs[p.get("frame", "DEF-body_mid")]
    fm = pose_matrix(fr) @ fr.bone.matrix_local.inverted()
    head_rest = arm.data.bones["DEF-arm." + s].head_local
    head = pose_matrix(sh) @ sh.bone.matrix_local.inverted() @ head_rest

    def orient(at):
        b = (head - at).normalized()
        R = (head_rest - rest.translation).normalized().rotation_difference(b)
        if "face" in p:
            f = fm.to_3x3().normalized() @ Vector(p["face"])
            p1 = R @ PAD_DIR[s]
            p1, f = p1 - b * p1.dot(b), f - b * f.dot(b)
            if p1.length > 1e-6 and f.length > 1e-6:
                ang = p1.angle(f)
                R = Quaternion(b, ang if b.dot(p1.cross(f)) >= 0 else -ang) @ R
        return R

    at = fm @ Vector(p["at"])
    R = orient(at)
    if "press" in p:
        # "press": move the paw along this armature-space direction until its rigid surface touches the panel
        box = panel_box(spec["panel"])
        d = np.array(Vector(p["press"]).normalized())
        y_mid = (box[0][1] + box[1][1]) / 2
        for k in range(4):
            if k:
                R = orient(at)   # re-aim at the arm root, but never after the last press: contact is solved last
            Q = np.array(rw.to_3x3() @ R.to_matrix())
            P = np.array(at) + PAW_PTS[s] @ Q.T
            # the paw's leading point along d goes over the middle of the panel's thickness, so the press
            # lands on the edge whatever way the arm turns the paw
            at = at + Vector((0.0, y_mid - P[np.argmax(P @ d)][1], 0.0))
            P = np.array(at) + PAW_PTS[s] @ Q.T
            at = at + Vector(d * contact_shift(P, d, box))
    return Matrix.Translation(at) @ rw @ R.to_matrix().to_4x4() @ rest.to_3x3().to_4x4()


def set_pose(arm, spec):
    pbs = arm.pose.bones
    for pb in pbs:
        pb.location = (0, 0, 0)
        pb.rotation_quaternion = (1, 0, 0, 0)
        pb.scale = (1, 1, 1)
    root = pbs["root"]
    for p in all_props():
        root[p] = 0.0
    for p, v in spec.get("props", {}).items():
        if p not in root:
            raise KeyError("unknown property " + p)
        root[p] = float(v)
    for name, t in spec.get("bones", {}).items():
        pb = pbs[name]
        if "rot" in t:
            pb.rotation_quaternion = bone_rot(pb, t["rot"])
        if "scale" in t:
            pb.scale = bone_scale(pb, t["scale"])
        if "loc" in t:
            pb.location = pb.bone.matrix_local.to_3x3().inverted() @ Vector(t["loc"])
    for s, (fwd, up) in spec.get("orbit", {}).items():
        pb = pbs["DEF-shoulder." + s]
        rb = pb.bone.matrix_local.to_quaternion()
        pb.rotation_quaternion = rb.inverted() @ orbit_rot(s, fwd, up) @ rb
    for s, p in spec.get("paws", {}).items():
        sh, paw = pbs["DEF-shoulder." + s], pbs["DEF-paw." + s]
        target = paw_target(arm, spec, s, p)
        to_basis = paw.bone.matrix_local.inverted() @ sh.bone.matrix_local @ pose_matrix(sh).inverted()
        paw.matrix_basis = to_basis @ target
        if "press" in p:
            # a squashed body scales the paw's parents unevenly; the paw's own loc/rot/scale cannot hold the
            # shear that leaves, so the keyed paw lands a few mm off the solved contact. Re-solve on the paw as
            # it is actually posed and move the target by what is left.
            d = np.array(Vector(p["press"]).normalized())
            box = panel_box(spec["panel"])
            rest_pts = np.array(paw.bone.head_local) + PAW_PTS[s]
            for _ in range(2):
                m = np.array(pose_matrix(paw) @ paw.bone.matrix_local.inverted())
                target = Matrix.Translation(Vector(d * contact_shift(rest_pts @ m[:3, :3].T + m[:3, 3], d, box))) @ target
                paw.matrix_basis = to_basis @ target


def key_pose(arm, frame):
    for pb in arm.pose.bones:
        g = pb.name
        pb.keyframe_insert("location", frame=frame, group=g)
        pb.keyframe_insert("rotation_quaternion", frame=frame, group=g)
        pb.keyframe_insert("scale", frame=frame, group=g)
    root = arm.pose.bones["root"]
    for p in all_props():
        root.keyframe_insert('["%s"]' % p, frame=frame, group="Face")


def make_action(arm, name, keys, loop=False, kind="pose"):
    act = bpy.data.actions.new(name)
    act.use_fake_user = True
    arm.animation_data.action = act
    for frame, spec in keys:
        set_pose(arm, spec)
        key_pose(arm, frame)
    frames = [f for f, _ in keys]
    if len(frames) == 1:
        set_pose(arm, keys[0][1])
        key_pose(arm, frames[0] + 1)
        frames.append(frames[0] + 1)
    act.use_frame_range = True
    act.frame_start, act.frame_end = min(frames), max(frames)
    act["loop"] = bool(loop)
    act["kind"] = kind
    panels = [(f, s["panel"]) for f, s in keys if "panel" in s]
    if panels:
        # review panel per keyed frame: [frame, centre x, back y, top z, ...] (render-only stand-in)
        if len(keys) == 1:
            panels.append((frames[1], panels[0][1]))
        act["vie_panel"] = [float(v) for f, pn in panels for v in (f, *pn)]
        act["vie_panel_size"] = list(PANEL_SIZE)
    return act


def merge(*specs):
    out = {"props": {}, "bones": {}, "orbit": {}, "paws": {}}
    for s in specs:
        for k in ("props", "bones", "orbit", "paws"):
            out[k].update(s.get(k, {}))
        if "panel" in s:
            out["panel"] = s["panel"]
    return out


# ---------------------------------------------------------------- dense motions

def _items(spec):
    out = {}
    for k, v in spec.get("props", {}).items():
        out[("props", k)] = np.array([v], float)
    for b, t in spec.get("bones", {}).items():
        for ch, v in t.items():
            out[("bones", b, ch)] = np.array(v, float)
    for s, v in spec.get("orbit", {}).items():
        out[("orbit", s)] = np.array(v, float)
    for s, p in spec.get("paws", {}).items():
        if "off" in p:
            raise ValueError("a dense motion needs 'at' paw targets")
        for ch in ("at", "face", "rot"):
            if ch in p:
                out[("paws", s, ch)] = np.array(p[ch], float)
    if "panel" in spec:
        out[("panel",)] = np.array(spec["panel"], float)
    return out


def _default(key):
    if key[0] == "props":
        return np.zeros(1)
    if key[0] == "bones":
        return np.ones(3) if key[2] == "scale" else np.zeros(3)
    if key[0] == "orbit":
        return np.zeros(2)
    if key[0] == "paws":
        return {"at": np.array(paw_rest(key[1])), "face": np.array(PAD_DIR[key[1]]), "rot": np.zeros(3)}[key[2]]
    raise KeyError("every key of a dense motion needs %s" % (key,))


def paw_rest(s):
    return tuple(bpy.data.objects["CH_Vie_Body"]["vie_paw_" + s])


def dense(keys):
    """Every frame between the keys: monotone cubic (Hermite) per channel, flat at holds and turning points.
    A paw missing from a key is at rest; paw "frame" and "press" come from the keys that name them."""
    keys = sorted(keys, key=lambda k: k[0])
    items = [_items(s) for _, s in keys]
    names = sorted(set().union(*items), key=str)
    meta = {}
    for _, s in keys:
        for side, p in s.get("paws", {}).items():
            m = {k: p[k] for k in ("frame", "press") if k in p}
            if meta.setdefault(side, m) != m:
                raise ValueError("paw frame/press must not change inside a dense motion")
    T = np.array([f for f, _ in keys], float)
    V = np.array([np.concatenate([it[n] if n in it else _default(n) for n in names]) for it in items])
    sizes = [len(next(it[n] for it in items if n in it)) for n in names]
    m = np.zeros_like(V)
    for i in range(1, len(T) - 1):
        a, b = V[i] - V[i - 1], V[i + 1] - V[i]
        m[i] = np.where(a * b > 0, (V[i + 1] - V[i - 1]) / (T[i + 1] - T[i - 1]), 0.0)
    out = []
    for f in range(int(T[0]), int(T[-1]) + 1):
        i = min(int(np.searchsorted(T, f, side="right")) - 1, len(T) - 2)
        h = T[i + 1] - T[i]
        u = (f - T[i]) / h
        h00, h10, h01, h11 = 2 * u**3 - 3 * u**2 + 1, u**3 - 2 * u**2 + u, -2 * u**3 + 3 * u**2, u**3 - u**2
        v = h00 * V[i] + h10 * h * m[i] + h01 * V[i + 1] + h11 * h * m[i + 1]
        spec = {"props": {}, "bones": {}, "orbit": {}, "paws": {}}
        j = 0
        for n, k in zip(names, sizes):
            x = v[j:j + k]
            j += k
            if n[0] == "props":
                spec["props"][n[1]] = float(x[0])
            elif n[0] == "bones":
                spec["bones"].setdefault(n[1], {})[n[2]] = tuple(x)
            elif n[0] == "orbit":
                spec["orbit"][n[1]] = tuple(x)
            elif n[0] == "paws":
                spec["paws"].setdefault(n[1], dict(meta.get(n[1], {})))[n[2]] = tuple(x)
            else:
                spec["panel"] = tuple(x)
        out.append((f, spec))
    return out


def eyes(**kw):
    """eyes(blink=1) for both eyes, eyes(L_wide=.4) for one."""
    out = {}
    for k, v in kw.items():
        if k[:2] in ("L_", "R_"):
            out["eye_%s_%s" % (k[0], k[2:])] = v
        else:
            out["eye_L_" + k] = v
            out["eye_R_" + k] = v
    return {"props": out}


def mouth(**kw):
    return {"props": {"mouth_" + k: v for k, v in kw.items()}}


def body(squash=1.0, lean=(0, 0, 0), mid=(0, 0, 0), upper=(0, 0, 0), loc=(0, 0, 0)):
    k = 1.0 / math.sqrt(squash)
    out = {"DEF-body": {"scale": (k, k, squash), "rot": lean}, "DEF-body_mid": {"rot": mid},
           "DEF-body_upper": {"rot": upper}}
    if any(loc):
        out["root"] = {"loc": loc}
    return {"bones": out}


def lobes(spread=0.0, each=None):
    out = {}
    for az, *_ in vb.LOBES:
        name = "DEF-lobe_" + LOBE_NAMES[az]
        a = math.radians(az)
        axis = Vector((-math.sin(a), math.cos(a), 0))
        sp = (each or {}).get(LOBE_NAMES[az], spread)
        q = Quaternion(axis, math.radians(-sp))
        out[name] = {"rot": tuple(math.degrees(x) for x in q.to_euler("XYZ"))}
    return {"bones": out}


def paws(L=None, R=None, both=None):
    out = {}
    if both is not None:
        out["L"], out["R"] = both, mirror_paw(both)
    if L is not None:
        out["L"] = L
    if R is not None:
        out["R"] = R
    return {"paws": out}


def orbit(L=None, R=None, both=None):
    out = {}
    if both is not None:
        out["L"] = out["R"] = both
    if L is not None:
        out["L"] = L
    if R is not None:
        out["R"] = R
    return {"orbit": out}


# reach targets, rest coordinates of the L side (R mirrors): paw centres, "face" = where the pads look
UP = "DEF-body_upper"
EYE_RUB = {"at": (0.230, -0.470, 0.700), "frame": UP, "face": (-0.45, 0.85, 0.05)}
CHIN = {"at": (0.070, -0.490, 0.365), "frame": UP, "face": (-0.25, 0.45, 0.85)}
HEART = {"at": (0.098, -0.545, 0.470), "face": (-0.25, -0.95, 0.20)}
CHEER = {"at": (0.540, -0.200, 0.700), "face": (0.10, -1.0, 0.30)}
WAVE = {"at": (0.575, -0.120, 0.790), "face": (0.0, -1.0, 0.10)}
REACH_UP = {"at": (0.585, -0.080, 0.860), "face": (0.15, -0.70, 0.70)}


WIN_PANEL = (0.0, -0.49, 0.34)     # hold: panel in front of Vie, top edge under the mouth
WIN_GRIP_X = 0.35                  # paw centres this far either side of the panel centre (closer: elbow folds)


def window(panel=WIN_PANEL):
    """Both paws resting on the panel's top edge: pads down and a little forward, pressed onto the edge."""
    cx, yb, zt = panel
    t = PANEL_SIZE[1]
    grip = {"at": (cx + WIN_GRIP_X, yb - t / 2, zt + 0.12), "frame": "root", "face": (0.0, -0.35, -1.0),
            "press": (0.0, 0.0, -1.0)}
    right = dict(grip, at=(cx - WIN_GRIP_X, yb - t / 2, zt + 0.12))
    return {"panel": panel, "paws": {"L": grip, "R": right}}


def window_hold(panel=WIN_PANEL, side=0.0):
    return merge(eyes(look_down=0.3), mouth(smile=0.7), body(lean=(2, 0, 0), mid=(2, side, 0), upper=(2, side, 0)),
                 orbit(both=(30, 0)), window(panel))


def window_pull(panel=(0.0, -0.47, 0.37), side=0.0):
    """Leaning back to pull the panel in (side > 0 also leans toward the panel's right end)."""
    return merge(eyes(look_down=0.25, half=0.25), mouth(wide=0.6, closed=0.35),
                 body(squash=1.04, lean=(-4, 0, 0), mid=(-2, side, 0), upper=(-3, side, 0)), lobes(-4),
                 orbit(both=(30, 0)), window(panel))


def at(p, dx=0.0, dy=0.0, dz=0.0, **kw):
    """A reach target moved by (dx, dy, dz); kw overrides (face, rot, frame)."""
    out = dict(p, at=(p["at"][0] + dx, p["at"][1] + dy, p["at"][2] + dz))
    out.update(kw)
    return out


def library():
    """Expressions, poses and deformation tests. Paw targets: "off" = (out, up, forward) metres from the
    orbited rest paw, in the orbited frame; "rot" = extra world rotation (degrees, XYZ)."""
    exp = {
        "Happy": merge(eyes(half=0.12), mouth(smile=1.0), body(squash=1.02, upper=(-3, 0, 0)), lobes(-2), orbit(both=(6, 5)),
                       paws(both={"off": (0.02, 0.01, 0.0), "rot": (0, 12, 0)})),
        "Excited": merge(eyes(wide=0.55), mouth(happysmile=1.0), body(squash=1.05, upper=(-4, 0, 0)),
                         orbit(both=(12, 6)), lobes(-4), paws(both=CHEER)),
        "Curious": merge(eyes(look_left=0.75, L_wide=0.45, R_wide=0.10), mouth(roundo=0.45),
                         body(mid=(0, 5, 0), upper=(0, 6, 4)), lobes(each={"front.L": -4, "back.L": -4}), orbit(L=(12, 8)),
                         paws(L={"off": (0.03, 0.01, 0.0), "rot": (-15, 0, 0)})),
        "Thinking": merge(eyes(look_up=0.75, look_right=0.45, half=0.15), mouth(closed=1.0),
                          body(mid=(2, -3, 0), upper=(4, -4, -3)), orbit(L=(30, 0)), paws(L=CHIN)),
        "Surprised": merge(eyes(wide=1.0), mouth(roundo=1.0), body(squash=1.07, upper=(-5, 0, 0)),
                           orbit(both=(0, 14)), lobes(-6),
                           paws(both={"off": (0.05, 0.02, 0.0), "rot": (0, 35, 0)})),
        "Tired": merge(eyes(half=0.78, look_down=0.45), mouth(roundo=0.40, closed=0.45),   # sleepy, not grumpy:
                       # a round drooping lid that keeps its highlight; Happy or Blink on top give a squint or a slit
                       body(squash=0.95, mid=(3, 4, 0), upper=(5, 7, 5)), orbit(both=(4, -8)), lobes(5),
                       paws(both={"off": (0.0, -0.01, 0.0), "rot": (10, -20, 0)})),
        "Sleeping": merge(eyes(blink=1.0), mouth(closed=1.0),
                          body(squash=0.94, mid=(5, 3, 0), upper=(7, 4, 0)), orbit(both=(8, -8)), lobes(7),
                          paws(both={"off": (0.0, -0.02, 0.0), "rot": (15, -25, 0)})),
        "Giggling": merge(eyes(happy=1.0), mouth(happysmile=0.7, wide=0.3), body(squash=0.97, upper=(3, 5, 4)),
                          orbit(R=(30, 0)), lobes(-2),
                          paws(R=mirror_paw(at(CHIN, dx=0.02, dy=-0.04, dz=0.03, face=(-0.2, 0.75, 0.6))),
                               L={"off": (0.02, 0.0, 0.02)})),
        "Speaking": merge(eyes(wide=0.15), mouth(open=0.65), body(upper=(0, 0, 3)), orbit(L=(20, 0)),
                          paws(L={"off": (0.02, 0.03, 0.0), "rot": (-60, 0, 10)})),
    }
    pose = {
        "WaveOne": merge(eyes(happy=1.0), mouth(happysmile=0.8), body(upper=(0, -4, -3)), orbit(L=(10, 6)),
                         paws(L=WAVE)),
        "WaveTwo": merge(eyes(happy=1.0), mouth(happysmile=1.0), body(squash=1.04), orbit(both=(10, 6)),
                         paws(both=WAVE)),
        "Thinking": exp["Thinking"],
        "Heart": merge(eyes(happy=1.0), mouth(smile=1.0), body(mid=(4, 0, 0), upper=(-4, 0, 0)),
                       orbit(both=(30, 4)), paws(both=HEART)),
        "EyeRub": merge(eyes(blink=1.0), mouth(wide=0.5, open=0.3), body(mid=(6, 0, 0), upper=(10, 0, 0)),
                        orbit(both=(26, 4)), paws(both=EYE_RUB)),
        "Sleeping": exp["Sleeping"],
        "Yawn": merge(eyes(blink=1.0), mouth(yawn=1.0), body(squash=1.06, upper=(-6, 0, 0)), lobes(-4),
                      orbit(both=(0, 6)), paws(both=REACH_UP)),
        "WindowHold": window_hold(),
        "WindowPull": window_pull(),
    }
    deform = {
        "Neutral": {},
        "Squash": merge(body(squash=0.82), lobes(10)),
        "Stretch": merge(body(squash=1.18), lobes(-8)),
        "SideLean": merge(body(mid=(0, 7, 0), upper=(0, 9, 0)), lobes(each={"front.R": 5, "back.R": 5})),
        "LeanForward": merge(body(lean=(4, 0, 0), mid=(6, 0, 0), upper=(8, 0, 0))),
        "ArmExtend": merge(paws(L={"off": (0.13, 0.0, 0.0)}, R={"off": (0.12, 0.0, 0.0)}),
                           orbit(R=(30, 0))),
        "ArmRaise": merge(orbit(L=(4, 8), R=(0, -14)), paws(L=REACH_UP,
                          R={"off": (0.05, -0.02, 0.0), "rot": (0, 30, 0)})),
        "Reach": merge(body(squash=1.06, lean=(6, 0, 0), mid=(5, 0, 0)), orbit(both=(34, 2)),
                       paws(both={"off": (0.11, 0.02, 0.03)}), lobes(-4)),
        "Collapse": merge(eyes(half=1.0, blink=0.35), mouth(sad=0.6, open=0.2), body(squash=0.80, mid=(6, 0, 0),
                          upper=(6, 0, 0)), lobes(14), orbit(both=(0, -8)),
                          paws(both={"off": (0.04, -0.03, 0.0), "rot": (0, -30, 0)})),
    }
    return exp, pose, deform


def motion_actions(arm, exp, pose):
    def blink(v):
        return eyes(blink=v)
    neutral = {}
    acts = []
    acts.append(make_action(arm, "MOTION_Blink", [
        (1, neutral), (14, neutral), (17, blink(1.0)), (19, blink(1.0)), (23, neutral), (40, neutral),
        (43, blink(1.0)), (45, merge(blink(0.5))), (48, neutral), (60, neutral)], loop=True, kind="motion"))

    # reach motions are keyed on every frame (dense): the paw path goes round the body through a waypoint
    w = pose["WaveOne"]
    wp = merge(w, paws(L=at(WAVE, at=(0.660, -0.120, 0.560))))
    keys = [(1, neutral), (7, wp), (13, merge(w, paws(L=at(WAVE, dx=-0.02, rot=(0, -18, 0)))))]
    for i, f in enumerate(range(21, 60, 8)):
        sgn = 1 if i % 2 == 0 else -1
        keys.append((f, merge(w, paws(L=at(WAVE, dx=0.025 * sgn, rot=(0, 18 * sgn, 0))))))
    keys += [(64, w), (70, wp), (78, neutral), (84, neutral)]
    acts.append(make_action(arm, "MOTION_Wave", dense(keys), kind="motion"))

    e = pose["EyeRub"]
    wp = merge(e, eyes(blink=0.6), paws(both=at(EYE_RUB, at=(0.500, -0.360, 0.500))))
    keys = [(1, neutral), (8, wp), (16, e)]
    for i, f in enumerate(range(20, 44, 4)):
        sgn = 1 if i % 2 == 0 else -1
        keys.append((f, merge(e, paws(both=at(EYE_RUB, dx=-0.014 * sgn, dz=0.012 * sgn)))))
    keys += [(46, e), (52, wp), (60, neutral), (66, neutral)]
    acts.append(make_action(arm, "MOTION_EyeRub", dense(keys), kind="motion"))

    h = pose["Heart"]
    pulse = merge(h, body(squash=1.03, mid=(4, 0, 0), upper=(-4, 0, 0)), lobes(-3))
    # waypoint high and in front: a low sweep under the cheeks drags the arm-root skin into a web
    wp = merge(h, paws(both=at(HEART, at=(0.220, -0.580, 0.550))))
    wp0 = merge(h, paws(both=at(HEART, at=(0.400, -0.420, 0.450))))   # out to the side first, then up and in
    keys = [(1, neutral), (6, wp0), (11, wp), (16, h), (22, pulse), (28, h), (34, pulse), (40, h), (45, wp),
            (50, wp0), (56, neutral), (62, neutral)]
    acts.append(make_action(arm, "MOTION_Heart", dense(keys), kind="motion"))

    y = pose["Yawn"]
    wp = {"at": (0.660, -0.100, 0.600)}
    keys = [(1, neutral),
            (8, merge(eyes(half=0.5), mouth(open=0.4), body(squash=0.97), lobes(2), orbit(both=(0, 3)),
                      paws(both=at(REACH_UP, **wp)))),
            (18, y), (30, merge(y, body(squash=1.08, upper=(-7, 0, 0)), lobes(-5))),
            (38, merge(eyes(half=0.7), mouth(closed=0.5, smile=0.3), body(squash=0.96), lobes(3),
                       orbit(both=(0, 3)), paws(both=at(REACH_UP, **wp)))),
            (46, merge(eyes(half=0.3))), (54, neutral)]
    acts.append(make_action(arm, "MOTION_Yawn", dense(keys), kind="motion"))

    # window pull (rig check only, not the final A02): the panel comes in from Vie's left (screen right)
    keys = [(1, window_hold((0.16, -0.49, 0.33), side=6)), (8, window_hold((0.16, -0.49, 0.33), side=6)),
            (16, merge(window_hold((0.18, -0.49, 0.33), side=8), body(squash=0.96, lean=(3, 0, 0), mid=(2, 8, 0),
                                                                        upper=(3, 8, 0)), lobes(3))),
            (34, window_pull((0.02, -0.48, 0.36), side=-5)),
            (40, merge(window_pull((-0.01, -0.48, 0.355), side=-2), body(squash=0.98, lean=(-2, 0, 0)))),
            (48, window_hold()), (60, window_hold())]
    acts.append(make_action(arm, "MOTION_WindowPull", dense(keys), kind="motion"))
    acts.append(make_action(arm, "MOTION_SquashStretch", [
        (1, neutral), (10, merge(body(squash=0.84), lobes(10))), (14, merge(body(squash=0.84), lobes(12))),
        (22, merge(body(squash=1.16, loc=(0, 0, 0.06)), lobes(-9))),
        (30, merge(body(squash=0.95, loc=(0, 0, 0.02)), lobes(5))), (36, merge(body(squash=1.03), lobes(-2))),
        (44, neutral), (50, neutral)], loop=True, kind="motion"))
    acts.append(make_action(arm, "MOTION_Gaze", [
        (1, neutral), (8, neutral), (16, eyes(look_left=1.0)), (28, eyes(look_left=1.0)),
        (38, eyes(look_right=1.0)), (50, eyes(look_right=1.0)), (58, eyes(look_up=1.0)),
        (68, eyes(look_up=1.0)), (76, eyes(L_look_right=1.0, R_look_left=1.0)),
        (88, eyes(L_look_right=1.0, R_look_left=1.0)), (96, eyes(look_down=1.0)), (106, eyes(look_down=1.0)),
        (116, neutral), (124, neutral)], loop=True, kind="motion"))
    seq, f = [(1, neutral)], 1
    for k in ("smile", "happysmile", "open", "roundo", "wide", "closed", "sad", "yawn", "neutral"):
        seq.append((f + 6, mouth(**{k: 1.0})))
        seq.append((f + 14, mouth(**{k: 1.0})))
        f += 16
    seq.append((f + 6, neutral))
    acts.append(make_action(arm, "MOTION_Mouth", seq, loop=False, kind="motion"))
    return acts


# ---------------------------------------------------------------- main

def main(a):
    master = os.path.abspath(a.master)
    out = os.path.abspath(a.out)
    if os.path.normcase(master) == os.path.normcase(out):
        raise RuntimeError("the rig must not overwrite the master")
    bpy.ops.wm.open_mainfile(filepath=master, load_ui=False)
    scene = bpy.context.scene
    scene.render.fps = 30
    low = bpy.data.collections["LOW"]
    rigc = bpy.data.collections.new("RIG")
    scene.collection.children.link(rigc)
    obj = bpy.data.objects
    body = obj["CH_Vie_Body"]

    # 1. apply Subdivision 1 to the body (the delivered, skinned surface)
    dg = bpy.context.evaluated_depsgraph_get()
    me = bpy.data.meshes.new_from_object(body.evaluated_get(dg))
    old = body.data
    body.modifiers.clear()
    body.data = me
    bpy.data.meshes.remove(old)
    me.name = "CH_Vie_Body"
    body_P = world_coords(body)
    body_polys = [tuple(p.vertices) for p in body.data.polygons]
    bvh_body = BVHTree.FromPolygons([Vector(p) for p in body_P], body_polys)
    g = 0.0195
    # grounding offset of the master: refine against the sculpt (pre-grounding coordinates)
    best = min((float(np.abs(vb.sdf_full(body_P - np.array((0, 0, gg)))).mean()), gg)
               for gg in np.linspace(0.0, 0.04, 401))
    g = best[1]
    log("subdivided body: %d verts, %d faces; grounding offset %.4f" % (len(body_P), len(body_polys), g))

    # 2. merge eye + sparkles and mouth + tongue (same deformation, same shape keys)
    for s, _ in SIDES:
        join(obj["CH_Vie_Eye." + s], [obj["CH_Vie_EyeHighlight." + s]])
    join(obj["CH_Vie_Mouth"], [obj["CH_Vie_Tongue"]])

    # 3. shape keys (computed before skinning, in the rest pose)
    keys = {}
    for s, sign in SIDES:
        eye = obj["CH_Vie_Eye." + s]
        keys[eye.name] = build_eye_keys(eye, sign, bvh_body, world_coords(eye))
    mouth_ob = obj["CH_Vie_Mouth"]
    keys[mouth_ob.name] = build_mouth_keys(mouth_ob, bvh_body, world_coords(mouth_ob))

    # 4. armature and weights
    for s, _ in SIDES:
        pads = world_coords(obj["CH_Vie_PawPads." + s]).mean(axis=0)
        PAD_DIR[s] = (Vector(pads) - Vector(body["vie_paw_" + s])).normalized()
    arm = build_armature(rigc, body, g)
    W = smooth_weights(body_weights(body_P, body, g), body_P, body_polys, body)
    names, M_body = prune(W, len(body_P))
    write_groups(body, names, M_body)
    decals = [o for o in low.objects if o.type == "MESH" and o != body and not o.name.startswith("CH_Vie_PawPads")]
    for ob in decals:
        Mi = interpolated_weights(world_coords(ob), body_P, body_polys, names, M_body)
        _, Mi = prune({n: Mi[:, j] for j, n in enumerate(names)}, len(Mi))
        write_groups(ob, names, Mi)
    for s, _ in SIDES:
        rigid = body_P[M_body[:, names.index("DEF-paw." + s)] > 0.98]
        PAW_PTS[s] = np.vstack([rigid, world_coords(obj["CH_Vie_PawPads." + s])]) - np.array(body["vie_paw_" + s])
        pads = obj["CH_Vie_PawPads." + s]
        pads.vertex_groups.clear()
        pads.vertex_groups.new(name="DEF-paw." + s).add(list(range(len(pads.data.vertices))), 1.0, "REPLACE")
    for ob in sorted(low.objects, key=lambda o: o.name):
        mw = ob.matrix_world.copy()
        ob.parent = arm
        ob.matrix_world = mw
        m = ob.modifiers.new("Armature", "ARMATURE")
        m.object = arm

    # 5. shape keys and drivers
    for name, kd in keys.items():
        ob = obj[name]
        add_keys(ob, kd)
        for kb in ob.data.shape_keys.key_blocks[1:]:
            if name.startswith("CH_Vie_Eye."):
                drive(kb, arm, "eye_%s_%s" % (name[-1], EYE_PROPS[kb.name]))
            else:
                drive(kb, arm, MOUTH_PROPS[kb.name])

    # 6. actions (rest first, so the file opens in the rest pose)
    arm.animation_data_create()
    exp, pose, deform = library()
    acts = [make_action(arm, "REST", [(1, {})], kind="rest")]
    acts += [make_action(arm, "EXP_" + k, [(1, v)], kind="expression") for k, v in exp.items()]
    acts += [make_action(arm, "POSE_" + k, [(1, v)], kind="pose") for k, v in pose.items()]
    acts += [make_action(arm, "DEFORM_" + k, [(1, v)], kind="deform") for k, v in deform.items()]
    acts += motion_actions(arm, exp, pose)
    arm.animation_data.action = bpy.data.actions["REST"]
    set_pose(arm, {})
    scene.frame_start, scene.frame_end = 1, 2
    scene.frame_set(1)

    # 7. stats
    bpy.context.view_layer.update()
    infl = {}
    tris = 0
    dg = bpy.context.evaluated_depsgraph_get()
    for ob in low.objects:
        vg = {g_.index: g_.name for g_ in ob.vertex_groups}
        mx = max(len([x for x in v.groups if x.weight > 0]) for v in ob.data.vertices)
        sums = [sum(x.weight for x in v.groups) for v in ob.data.vertices]
        infl[ob.name] = {"max_influences": mx, "min_sum": round(min(sums), 4), "max_sum": round(max(sums), 4),
                         "groups": sorted(vg.values()),
                         "shape_keys": [k.name for k in ob.data.shape_keys.key_blocks[1:]] if ob.data.shape_keys else []}
        tris += sum(len(p.vertices) - 2 for p in ob.data.polygons)
    st = {
        "blender": bpy.app.version_string, "grounding_offset": round(g, 4),
        "bones": [b.name for b in arm.data.bones], "deform_bones": [b.name for b in arm.data.bones if b.use_deform],
        "constraints": {pb.name: [c.type for c in pb.constraints] for pb in arm.pose.bones if pb.constraints},
        "props": all_props(), "meshes": infl, "tris": tris,
        "actions": {a_.name: [int(a_.frame_start), int(a_.frame_end), bool(a_["loop"]), a_["kind"]] for a_ in acts},
    }
    log("bones %d (deform %d), tris %d, actions %d" % (len(st["bones"]), len(st["deform_bones"]), tris, len(acts)))
    for n, r in infl.items():
        log("  %-24s max infl %d  sum %.3f..%.3f  keys %d" % (n, r["max_influences"], r["min_sum"], r["max_sum"],
                                                              len(r["shape_keys"])))

    os.makedirs(os.path.dirname(out), exist_ok=True)
    if os.path.exists(out):
        os.remove(out)
    bpy.ops.wm.save_as_mainfile(filepath=out, compress=True, relative_remap=True)
    if os.path.exists(out + "1"):
        os.remove(out + "1")
    log("saved", out)
    if a.stats:
        os.makedirs(os.path.dirname(os.path.abspath(a.stats)), exist_ok=True)
        with open(a.stats, "w", encoding="utf-8") as f:
            json.dump(st, f, indent=2)
        log("stats", a.stats)


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser()
    p.add_argument("--master", default=os.path.join(ASSET_DIR, "CH_Vie_master.blend"))
    p.add_argument("--out", default=os.path.join(ASSET_DIR, "CH_Vie_rig.blend"))
    p.add_argument("--stats", default="")
    main(p.parse_args(argv))
