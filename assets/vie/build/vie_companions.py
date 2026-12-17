"""KL-014E companions and FX: CP_Cat, CP_Dog, CP_Bird and FX_Heart (built in code, no textures).

Used by vie_anim_eggs.py (GLB export) and vie_eggs_render.py (review renders); not run on its own.

Each companion is a small hierarchy of rigid, smooth-shaded parts (root empty, body, head, eyes, legs or wings,
tail, ears) animated by object TRS only, so the GLB needs no skin. Parts face -Y (the camera) like Vie; while
walking the root turns about 45 degrees toward the direction of travel, so the face stays in view. Units are
metres in Vie's root space: z 0 is the ground line under Vie, +X is screen right.

Motion comes from a short list of track keys per Easter Egg (position, yaw, look weight, sit, bow, ...); the
gait, tail, ears, wing flaps, blinks and the head turning toward Vie are derived per frame from those keys and
from Vie's own root motion, so the two characters stay in step without hand-keying both.
"""
import math

import bmesh
import bpy
import numpy as np
from mathutils import Euler, Matrix, Vector

FPS = 30
VIE_HEAD_Z = 0.62        # Vie's eye height above its root (m)


# ---------------------------------------------------------------- materials

def lin(h):
    rgb = tuple(int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))
    return tuple(c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in rgb)


def mat(name, hexs, rough=0.55, emit=0.0):
    if name in bpy.data.materials:
        return bpy.data.materials[name]
    m = bpy.data.materials.new(name)
    if bpy.app.version < (5, 0, 0):
        m.use_nodes = True
    col = lin(hexs) + (1.0,)
    bsdf = next(nd for nd in m.node_tree.nodes if nd.type == "BSDF_PRINCIPLED")
    bsdf.inputs["Base Color"].default_value = col
    bsdf.inputs["Roughness"].default_value = rough
    if emit > 0:
        bsdf.inputs["Emission Color"].default_value = col
        bsdf.inputs["Emission Strength"].default_value = emit
    m.diffuse_color = col
    return m


def eye_mats():
    return mat("CP_Eye", "3A3550", rough=0.22), mat("CP_EyeHi", "FFFFFF", rough=0.4, emit=0.8)


# ---------------------------------------------------------------- primitives (bmesh)

def _mark(faces, mi, smooth=True):
    for f in faces:
        f.material_index = mi
        f.smooth = smooth


def sphere(bm, c, r, mi, seg=16, ring=8, rot=(0, 0, 0)):
    M = Matrix.Translation(c) @ Euler([math.radians(a) for a in rot]).to_matrix().to_4x4() @ Matrix.Diagonal((*r, 1))
    res = bmesh.ops.create_uvsphere(bm, u_segments=seg, v_segments=ring, radius=1.0, matrix=M)
    _mark({f for v in res["verts"] for f in v.link_faces}, mi)


def cone(bm, base, tip, r1, r2, mi, seg=10, flat=1.0, smooth=True):
    base, tip = Vector(base), Vector(tip)
    d = tip - base
    q = d.normalized().to_track_quat("Z", "Y")
    M = Matrix.Translation((base + tip) / 2) @ q.to_matrix().to_4x4() @ Matrix.Diagonal((1, flat, 1, 1))
    res = bmesh.ops.create_cone(bm, cap_ends=True, cap_tris=True, segments=seg, radius1=r1, radius2=r2,
                                depth=d.length, matrix=M)
    _mark({f for v in res["verts"] for f in v.link_faces}, mi, smooth)


def tube(bm, pts, radii, mis, seg=10):
    """A bent tube through pts with rounded caps; mis = material index per segment."""
    pts = [Vector(p) for p in pts]
    rings = []
    for i, p in enumerate(pts):
        t = (pts[min(i + 1, len(pts) - 1)] - pts[max(i - 1, 0)]).normalized()
        a = Vector((1, 0, 0)) if abs(t.x) < 0.9 else Vector((0, 1, 0))
        u = t.cross(a).normalized()
        v = t.cross(u).normalized()
        rings.append([bm.verts.new(p + radii[i] * (math.cos(k * 2 * math.pi / seg) * u +
                                                    math.sin(k * 2 * math.pi / seg) * v)) for k in range(seg)])
    for i in range(len(rings) - 1):
        faces = [bm.faces.new((rings[i][k], rings[i][(k + 1) % seg], rings[i + 1][(k + 1) % seg], rings[i + 1][k]))
                 for k in range(seg)]
        _mark(faces, mis[min(i, len(mis) - 1)])
    t0 = (pts[0] - pts[1]).normalized()
    t1 = (pts[-1] - pts[-2]).normalized()
    c0 = bm.verts.new(pts[0] + t0 * radii[0] * 0.7)
    c1 = bm.verts.new(pts[-1] + t1 * radii[-1] * 0.7)
    _mark([bm.faces.new((c0, rings[0][(k + 1) % seg], rings[0][k])) for k in range(seg)], mis[0])
    _mark([bm.faces.new((c1, rings[-1][k], rings[-1][(k + 1) % seg])) for k in range(seg)], mis[-1])


def part(name, coll, prims, mats, parent=None, origin=(0, 0, 0)):
    """An object whose origin is its pivot; prims are (fn, args, kwargs) in object-local coordinates."""
    bm = bmesh.new()
    for fn, args, kw in prims:
        fn(bm, *args, **kw)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    for m in mats:
        me.materials.append(m)
    ob = bpy.data.objects.new(name, me)
    coll.objects.link(ob)
    ob.parent = parent
    ob.location = origin
    return ob


def empty(name, coll, parent=None, origin=(0, 0, 0)):
    ob = bpy.data.objects.new(name, None)
    coll.objects.link(ob)
    ob.parent = parent
    ob.location = origin
    ob.empty_display_size = 0.05
    return ob


S = lambda *a, **k: (sphere, a, k)
C = lambda *a, **k: (cone, a, k)
T = lambda *a, **k: (tube, a, k)


def eyes_part(name, coll, head, origin, dx, r, hi_r, hi_off):
    """Both eyes in one object (blink = scale z about the eye centre line)."""
    e, h = eye_mats()
    prims = []
    for sx in (1, -1):
        prims.append(S((sx * dx, 0, 0), r, 0, seg=14, ring=8))
        prims.append(S((sx * dx + hi_off[0], hi_off[1], hi_off[2]), (hi_r, hi_r * 0.6, hi_r), 1, seg=8, ring=4))
    return part(name, coll, prims, [e, h], head, origin)


# ---------------------------------------------------------------- companions

def build_cat(coll):
    """Peach cat: round head, pointed ears with pink insides, three forehead stripes, long upright tail."""
    fur, acc, pink = mat("CP_Cat_Fur", "F6C1A6"), mat("CP_Cat_Accent", "E49B7E"), mat("CP_Pink", "F4A3B4")
    root = empty("CP_Cat", coll)
    body = part("CP_Cat_Body", coll, [S((0, 0.01, 0), (0.088, 0.118, 0.078), 0, seg=18, ring=10)], [fur], root,
                (0, 0, 0.115))
    H = Vector((0, -0.035, 0.07))
    hp = [S(H, (0.105, 0.088, 0.09), 0, seg=20, ring=12)]
    for sx in (1, -1):
        hp.append(C((sx * 0.058, -0.03, 0.125), (sx * 0.078, -0.035, 0.20), 0.042, 0.006, 0, seg=10, flat=0.55))
        hp.append(C((sx * 0.058, -0.052, 0.125), (sx * 0.073, -0.054, 0.183), 0.026, 0.0, 2, seg=8, flat=0.35))
        hp.append(S(H + Vector((sx * 0.062, -0.064, -0.028)), (0.018, 0.006, 0.011), 2, seg=10, ring=5))
    for dx, dz in ((-0.026, -0.004), (0.0, 0.0), (0.026, -0.004)):
        hp.append(S(H + Vector((dx, -0.052, 0.072 + dz)), (0.008, 0.006, 0.019), 1, seg=8, ring=5, rot=(-38, 0, 0)))
    hp.append(S(H + Vector((0, -0.086, -0.012)), (0.014, 0.009, 0.010), 2, seg=10, ring=6))
    head = part("CP_Cat_Head", coll, hp, [fur, acc, pink], body, (0, -0.085, 0.06))
    eyes = eyes_part("CP_Cat_Eyes", coll, head, (0, -0.146, 0.082), 0.040, (0.021, 0.010, 0.027), 0.0075,
                     (0.007, -0.011, 0.011))
    legs = {}
    for k, (sx, sy) in {"FL": (1, -1), "FR": (-1, -1), "BL": (1, 1), "BR": (-1, 1)}.items():
        legs[k] = part("CP_Cat_Leg_" + k, coll, [S((0, 0, -0.04), (0.026, 0.028, 0.052), 0, seg=12, ring=6)], [fur],
                       body, (sx * 0.048, sy * 0.058, -0.03))
    tail = part("CP_Cat_Tail", coll, [T([(0, 0, 0), (0, 0.035, 0.03), (0, 0.055, 0.085), (0, 0.045, 0.14),
                                         (0, 0.02, 0.168)], [0.020, 0.019, 0.018, 0.017, 0.015], [0, 0, 0, 1], seg=10)],
                [fur, acc], body, (0, 0.105, 0.01))
    return {"kind": "cat", "root": root, "body": body, "head": head, "eyes": eyes, "legs": legs, "tail": tail,
            "ears": {}, "wings": {}, "body_z": 0.115, "stride": 0.11, "head_off": (0, -0.12, 0.245)}


def build_dog(coll):
    """Cream puppy: floppy caramel ears, caramel eye patch and back spot, muzzle with a round nose, a little
    tongue, short wagging tail."""
    fur, car, muz = mat("CP_Dog_Fur", "F5E3C8"), mat("CP_Dog_Caramel", "D9A066"), mat("CP_Dog_Muzzle", "FFF4E6")
    nose, pink = mat("CP_Dog_Nose", "5A3A2E", rough=0.3), mat("CP_Pink", "F4A3B4")
    root = empty("CP_Dog", coll)
    body = part("CP_Dog_Body", coll, [S((0, 0.01, 0), (0.095, 0.13, 0.082), 0, seg=18, ring=10),
                                      S((0.022, 0.03, 0.066), (0.05, 0.058, 0.026), 1, seg=12, ring=6)],
                [fur, car], root, (0, 0, 0.125))
    H = Vector((0, -0.03, 0.075))
    hp = [S(H, (0.11, 0.095, 0.092), 0, seg=20, ring=12),
          S(H + Vector((0, -0.075, -0.032)), (0.054, 0.044, 0.037), 2, seg=14, ring=8),
          S(H + Vector((0, -0.118, -0.016)), (0.021, 0.014, 0.016), 3, seg=10, ring=6),
          S(H + Vector((0, -0.104, -0.064)), (0.016, 0.008, 0.012), 4, seg=10, ring=5),
          S(H + Vector((-0.040, -0.078, 0.016)), (0.036, 0.012, 0.037), 1, seg=12, ring=6)]
    for sx in (1, -1):
        hp.append(S(H + Vector((sx * 0.064, -0.066, -0.034)), (0.016, 0.005, 0.010), 4, seg=10, ring=5))
    head = part("CP_Dog_Head", coll, hp, [fur, car, muz, nose, pink], body, (0, -0.095, 0.06))
    eyes = eyes_part("CP_Dog_Eyes", coll, head, (0, -0.113, 0.093), 0.042, (0.019, 0.009, 0.023), 0.007,
                     (0.006, -0.009, 0.009))
    ears = {}
    for s, sx in (("L", 1), ("R", -1)):
        ears[s] = part("CP_Dog_Ear_" + s, coll, [S((sx * 0.016, 0, -0.05), (0.030, 0.022, 0.066), 0, seg=12, ring=6,
                                                   rot=(0, sx * -14, 0))], [car], head,
                       tuple(H + Vector((sx * 0.086, -0.004, 0.056))))
    legs = {}
    for k, (sx, sy) in {"FL": (1, -1), "FR": (-1, -1), "BL": (1, 1), "BR": (-1, 1)}.items():
        legs[k] = part("CP_Dog_Leg_" + k, coll, [S((0, 0, -0.04), (0.030, 0.033, 0.055), 0, seg=12, ring=6)], [fur],
                       body, (sx * 0.05, sy * 0.062, -0.03))
    tail = part("CP_Dog_Tail", coll, [S((0, 0.012, 0.034), (0.021, 0.024, 0.046), 0, seg=12, ring=6, rot=(-28, 0, 0))],
                [car], body, (0, 0.12, 0.03))
    return {"kind": "dog", "root": root, "body": body, "head": head, "eyes": eyes, "legs": legs, "tail": tail,
            "ears": ears, "wings": {}, "body_z": 0.125, "stride": 0.12, "head_off": (0, -0.125, 0.26)}


def build_bird(coll):
    """Mint bird: one round body, pale belly, yellow beak, head tuft, small flapping wings and a tail fan."""
    mint, belly, wing = mat("CP_Bird_Mint", "A8E6CF"), mat("CP_Bird_Belly", "E2F7EC"), mat("CP_Bird_Wing", "7FCFAF")
    beak, pink = mat("CP_Bird_Beak", "FFC56B", rough=0.4), mat("CP_Pink", "F4A3B4")
    root = empty("CP_Bird", coll)
    bp = [S((0, 0, 0), (0.072, 0.068, 0.070), 0, seg=20, ring=12),
          S((0, -0.044, -0.018), (0.050, 0.030, 0.047), 1, seg=14, ring=8),
          S((0.006, -0.012, 0.080), (0.008, 0.006, 0.021), 2, seg=8, ring=5, rot=(0, 18, 0)),
          S((-0.009, -0.006, 0.076), (0.007, 0.006, 0.017), 2, seg=8, ring=5, rot=(0, -24, 0)),
          S((0, 0.074, 0.006), (0.030, 0.036, 0.008), 2, seg=10, ring=5, rot=(28, 0, 0)),
          C((0, -0.062, 0.008), (0, -0.094, 0.0), 0.016, 0.002, 3, seg=10, flat=0.8)]
    for sx in (1, -1):
        bp.append(S((sx * 0.046, -0.050, -0.006), (0.012, 0.005, 0.008), 4, seg=10, ring=5))
        bp.append(S((sx * 0.022, -0.012, -0.068), (0.008, 0.012, 0.005), 3, seg=8, ring=4))
    body = part("CP_Bird_Body", coll, bp, [mint, belly, wing, beak, pink], root, (0, 0, 0))
    eyes = eyes_part("CP_Bird_Eyes", coll, body, (0, -0.057, 0.020), 0.030, (0.013, 0.007, 0.016), 0.005,
                     (0.005, -0.0085, 0.007))
    wings = {}
    for s, sx in (("L", 1), ("R", -1)):
        # folded along the body side and hanging from the shoulder pivot; a flap swings it out and up about Y
        wings[s] = part("CP_Bird_Wing_" + s, coll, [S((sx * 0.008, 0.010, -0.030), (0.012, 0.032, 0.042), 0, seg=12,
                                                     ring=6, rot=(0, sx * -8, 0))], [wing], body,
                        (sx * 0.064, 0.004, 0.018))
    return {"kind": "bird", "root": root, "body": body, "head": body, "eyes": eyes, "legs": {}, "tail": None,
            "ears": {}, "wings": wings, "body_z": 0.0, "stride": 1.0, "head_off": (0, -0.06, 0.02)}


# ---------------------------------------------------------------- heart FX

HEART_FILL, HEART_RIM = "F7A8C4", "D27396"


def heart_mesh(name, width=0.13):
    """A puffy pastel heart facing the camera (-Y) with a darker flat rim just behind it, like the A03 stars."""
    n = 40
    ring = []
    for k in range(n):
        t = 2 * math.pi * k / n
        x = 16 * math.sin(t) ** 3
        z = 13 * math.cos(t) - 5 * math.cos(2 * t) - 2 * math.cos(3 * t) - math.cos(4 * t)
        ring.append((x, z))
    s = width / 32.0
    cz = 1.5                                       # optical centre of the outline
    ring = [(x * s, (z - cz) * s) for x, z in ring]
    t = width * 0.20
    V, F = [], []
    for scale, y in ((1.0, -t / 2), (0.62, -t / 2 - t * 0.55)):
        V += [(x * scale, y, z * scale) for x, z in ring]
    for scale, y in ((1.0, t / 2), (0.62, t / 2 + t * 0.4)):
        V += [(x * scale, y, z * scale) for x, z in ring]
    V += [(0, -t / 2 - t * 0.75, 0), (0, t / 2 + t * 0.5, 0)]
    fo, fi, bo, bi, cf, cb = 0, n, 2 * n, 3 * n, 4 * n, 4 * n + 1
    for k in range(n):
        k1 = (k + 1) % n
        F += [(fo + k, fo + k1, fi + k1, fi + k), (fi + k, fi + k1, cf), (bo + k1, bo + k, bi + k, bi + k1),
              (bi + k1, bi + k, cb), (fo + k1, fo + k, bo + k, bo + k1)]
    n_body = len(F)
    yb, base = t / 2 + 0.003, len(V)
    V += [(x * 1.16, yb + t * 0.4, z * 1.16) for x, z in ring] + [(0, yb + t * 0.4, 0)]
    F += [(base + n, base + (k + 1) % n, base + k) for k in range(n)]
    me = bpy.data.meshes.new(name)
    me.from_pydata(V, [], F)
    me.validate()
    me.materials.append(mat("FX_Heart_Fill", HEART_FILL, rough=0.45, emit=0.55))
    me.materials.append(mat("FX_Heart_Rim", HEART_RIM, rough=0.6))
    for i, p in enumerate(me.polygons):
        p.use_smooth = i < n_body
        p.material_index = 0 if i < n_body else 1
    return me


def build_heart(coll):
    root = empty("FX_Heart", coll)
    ob = bpy.data.objects.new("FX_Heart_Mesh", heart_mesh("FX_Heart_Mesh"))
    coll.objects.link(ob)
    ob.parent = root
    return {"kind": "heart", "root": root, "mesh": ob}


BUILDERS = {"cat": build_cat, "dog": build_dog, "bird": build_bird, "heart": build_heart}


# ---------------------------------------------------------------- tracks

TRACK_DEFAULT = {"x": 0.0, "y": 0.0, "z": 0.0, "yaw": 0.0, "look": 0.0, "sit": 0.0, "bow": 0.0, "wag": 0.0,
                 "flap": 1.0, "scale": 1.0, "spin": 0.0}


def sample_track(keys, N, hermite):
    """Track keys [(frame, {channel: value})] -> {channel: array(N)}; channels hold their last keyed value."""
    keys = sorted(keys, key=lambda k: k[0])
    frames = np.arange(1, N + 1, dtype=float)
    chans = set(TRACK_DEFAULT) | set().union(*[set(k) for _, k in keys])
    out = {}
    for ch in chans:
        pts, last = [], TRACK_DEFAULT.get(ch, 0.0)
        for f, k in keys:
            if ch in k:
                last = k[ch]
            pts.append((f, last))
        T = np.array([f for f, _ in pts], float)
        V = np.array([[v] for _, v in pts], float)
        out[ch] = hermite(T, V, frames)[:, 0]
    return out


def head_world(c, tr, i):
    """World position of the companion's eyes at sample i."""
    yaw = math.radians(tr["yaw"][i])
    hx, hy, hz = c["head_off"]
    x = tr["x"][i] + hx * math.cos(yaw) - hy * math.sin(yaw)
    y = tr["y"][i] + hx * math.sin(yaw) + hy * math.cos(yaw)
    return np.array((x, y, tr["z"][i] + hz))


def _key(ob, *paths, f):
    for p in paths:
        ob.keyframe_insert(p, frame=f)


def animate(c, tr, N, vie_loc, seed=0):
    """Key every frame 1..N of companion c from its sampled track and Vie's root locations (N x 3)."""
    kind = c["kind"]
    phase, prev = 0.0, None
    for i in range(N):
        f = i + 1
        pos = np.array((tr["x"][i], tr["y"][i], tr["z"][i]))
        speed = 0.0 if prev is None else float(np.linalg.norm((pos - prev)[:2]))
        prev = pos
        root, body = c["root"], c["body"]
        yaw = tr["yaw"][i]
        root.location = tuple(pos)
        root.rotation_euler = (0, 0, math.radians(yaw))
        root.scale = (tr["scale"][i],) * 3
        _key(root, "location", "rotation_euler", "scale", f=f)

        # look at Vie's eyes: head yaw/pitch relative to the body, blended by the track's look weight; when not
        # looking, the head turns a little back toward the camera so the face reads while walking
        hw = head_world(c, tr, i)
        tgt = np.array((vie_loc[i][0], vie_loc[i][1], vie_loc[i][2] + VIE_HEAD_Z))
        d = tgt - hw
        a = -math.radians(yaw)
        dlx, dly = d[0] * math.cos(a) - d[1] * math.sin(a), d[0] * math.sin(a) + d[1] * math.cos(a)
        look_yaw = math.degrees(math.atan2(dlx, -dly))
        look_yaw = max(-65.0, min(65.0, look_yaw))
        elev = math.degrees(math.atan2(d[2], math.hypot(d[0], d[1])))
        lw = float(np.clip(tr["look"][i], 0, 1))
        h_yaw = (1 - lw) * (-0.45 * yaw) + lw * look_yaw
        h_pitch = lw * max(-20.0, min(32.0, elev))
        tilt = lw * 9.0 * math.sin(2 * math.pi * f / 90.0 + seed)

        if kind == "bird":
            flap = float(tr["flap"][i])
            a_w = flap * (48.0 + 40.0 * math.sin(2 * math.pi * f / 6.0)) + (1 - flap) * 4.0
            for s, sg in (("L", -1), ("R", 1)):
                c["wings"][s].rotation_euler = (0, math.radians(sg * a_w), 0)
                _key(c["wings"][s], "rotation_euler", f=f)
            bob = 0.012 * math.sin(2 * math.pi * f / 12.0) * flap
            pitch = min(14.0, speed / 0.02 * 10.0)
            body.location = (0, 0, bob)
            body.rotation_euler = (math.radians(pitch - 0.5 * h_pitch), math.radians(tilt),
                                   math.radians(0.8 * h_yaw))
            _key(body, "location", "rotation_euler", f=f)
        else:
            stride = c["stride"]
            phase += speed / stride
            amp = min(1.0, speed / 0.010)
            sit, bow = float(tr["sit"][i]), float(tr["bow"][i])
            sw = math.radians(30.0) * amp
            ph = 2 * math.pi * phase
            legs = c["legs"]
            body_pitch = -16.0 * sit + 14.0 * bow
            for k, off in (("FL", 0.0), ("BR", 0.0), ("FR", math.pi), ("BL", math.pi)):
                r = sw * math.sin(ph + off)
                if k in ("FL", "FR"):
                    r += math.radians(-body_pitch - 48.0 * bow)
                else:
                    r += math.radians(-body_pitch - 62.0 * sit)
                legs[k].rotation_euler = (r, 0, 0)
                _key(legs[k], "rotation_euler", f=f)
            bounce = (0.014 if kind == "dog" else 0.008) * amp * abs(math.sin(ph))
            body.location = (0, 0, c["body_z"] - 0.028 * sit - 0.02 * bow + bounce)
            body.rotation_euler = (math.radians(body_pitch + 3.0 * amp * math.sin(2 * ph)), 0, 0)
            _key(body, "location", "rotation_euler", f=f)
            c["head"].rotation_euler = (math.radians(-h_pitch - body_pitch * 0.8), math.radians(tilt),
                                        math.radians(h_yaw))
            _key(c["head"], "rotation_euler", f=f)
            wag = float(tr["wag"][i])
            if kind == "cat":
                sway = 14.0 * math.sin(2 * math.pi * f / 44.0 + seed) + wag * 22.0 * math.sin(2 * math.pi * f / 10.0)
                c["tail"].rotation_euler = (math.radians(-8.0 * amp + 10 * sit), math.radians(sway), 0)
            else:
                sway = (10.0 + 30.0 * wag) * math.sin(2 * math.pi * f / (5.0 if wag > 0.3 else 9.0))
                c["tail"].rotation_euler = (math.radians(-6.0 * bow), math.radians(sway), 0)
            _key(c["tail"], "rotation_euler", f=f)
            for s, sg in (("L", 1), ("R", -1)):
                if s in c["ears"]:
                    flop = 10.0 * amp * math.sin(ph + 0.6) + 6.0 * lw
                    c["ears"][s].rotation_euler = (0, math.radians(sg * flop), 0)
                    _key(c["ears"][s], "rotation_euler", f=f)
        # blink: a two-frame lid every ~2.5 s, offset per companion
        b = (f + 23 * seed) % 76
        c["eyes"].scale = (1, 1, {0: 0.35, 1: 0.12, 2: 0.55}.get(b, 1.0))
        _key(c["eyes"], "scale", f=f)


def animate_heart(c, tr, N):
    for i in range(N):
        f = i + 1
        c["root"].location = (tr["x"][i], tr["y"][i], tr["z"][i])
        s = max(0.0, float(tr["scale"][i]))
        c["root"].scale = (s, s, s)
        c["root"].rotation_euler = (0, math.radians(tr["spin"][i]), 0)
        _key(c["root"], "location", "scale", "rotation_euler", f=f)


def tris(objs):
    n = 0
    for ob in objs:
        if ob.type == "MESH":
            n += sum(len(p.vertices) - 2 for p in ob.data.polygons)
    return n


def all_objects(c):
    out = []

    def walk(o):
        out.append(o)
        for ch in o.children:
            walk(ch)
    walk(c["root"])
    return out


def draw_calls(c):
    return sum(len({p.material_index for p in o.data.polygons}) for o in all_objects(c) if o.type == "MESH")
