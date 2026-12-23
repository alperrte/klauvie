"""
CH_Vie master build (KL-014A).

Headless and reproducible: every run builds the whole master from an empty scene.

  blender --background --factory-startup --offline-mode \
      --python assets/vie/build/vie_build.py -- [--out PATH] [--stats PATH]

Method (V4; V5 changes only the arm constants: slimmer root, rounder paw, tighter shoulder fillet)
  The form is a sculpt written as a signed distance field: a dome, a base, four bottom lobes and two
  round-cone arms, fused with a smooth minimum, so every crease and shoulder is a soft fillet (the
  lobes meet each other with a tight fillet, so the notches between them stay). A clean quad cage is
  then fitted onto that surface: rays from inside place the vertices, Laplacian relaxation with
  reprojection evens them out, each arm replaces a 5 x 5 block of body faces with a round tube of
  quads, and a last pass moves each cage vertex so that its Catmull-Clark limit position lies on the
  surface (the subdivided mesh does not shrink the form).

What it builds
  CH_Vie_Body          one quad cage: ghost body with both arms fused in, Subdivision level 1
  CH_Vie_Eye.L/.R      glossy eye lenses fitted to the body surface
  CH_Vie_EyeHighlight  two sparkles per eye, parented to the eye
  CH_Vie_Mouth/Tongue  flat decals on the face, tongue parented to the mouth
  CH_Vie_Blush.L/.R    soft alpha decals
  CH_Vie_PawPads.L/.R  one main pad and three toe beans per paw
  5 materials, 1 texture (blush mask, 128 px)

Conventions: 1 unit = 1 m, Z up, Vie faces -Y, origin at the lowest point of the hem.
.L is the +X side (Vie's own left).
Reference: design/references/vie-concept-v1.png (front/side/back panel and hero),
design/explorations/v2/directions/assets/vie-hero.png (face and paw detail).
"""
import argparse
import json
import math
import os
import sys

import bmesh
import bpy
import numpy as np  # bundled with Blender
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree

HERE = os.path.dirname(os.path.abspath(__file__))
ASSET_DIR = os.path.dirname(HERE)

# Palette, sRGB hex (design/VIE_CHARACTER.md)
BODY = "D7C6F6"
HIGHLIGHT = "EDE5FB"
SHADOW = "B39AD9"
BLUSH = "F6B4C8"
EYES = "3A2F4A"
EYE_GLOW = "8A76B0"  # derived: lighter violet crescent inside the lower eye (hero image), not a palette colour
EYE_RIM = "211A2B"   # derived: darker outer ring of the eye (hero image), not a palette colour

VERSION = "v4"
# V4 (owner review of V3: "egg-shaped and mechanical, pointed bulges and dents at the bottom, bad
# back, fist-like paws, hard eye sparkles, not the velvety jelly of the concept"). The lathe profile
# with a lobe field is replaced by an SDF sculpt and a fitted quad cage (see the header).
# Primary reference: the front, side and back panels and the hero of vie-concept-v1.png.
# V1 is kept in assets/vie/v1/, V2 in assets/vie/v2/, V3 in assets/vie/v3/.
#
# Measured on the concept front panel, H = height of the body (top to lowest point of the bottom):
#   width at 0.05 / 0.10 / 0.15 / 0.20 / 0.30 H below the top: 0.39 / 0.57 / 0.67 / 0.76 / 0.87 H
#   (a broad gumdrop dome; V3 was 0.50 H at 0.10 and read as an egg),
#   width at 0.05 / 0.10 / 0.15 / 0.20 / 0.25 H above the bottom: 0.62 / 0.72 / 0.785 / 0.835 / 0.873 H,
#   widest 0.91 H at 0.35 to 0.40 H below the top, 1.165 H across the paws.
# H = 0.95 m is inferred (no scale cue). The side panel reads almost as deep as wide; to keep clear
# of the V1 ball the depth is held at about 0.82 H.

# SDF primitives, metres, before grounding. Ellipsoid: (centre, radii).
HEAD = ((0.0, 0.0, 0.500), (0.435, 0.400, 0.430))   # the dome and the face: a broad gumdrop
BASE = ((0.0, 0.020, 0.300), (0.425, 0.385, 0.250))  # the full lower body, no waist
K_BASE = 0.12                                        # smooth-union radius head/base
# Bottom bulges: (azimuth deg, 0 = +X, -90 = front, +90 = back; distance from the axis; centre z;
# horizontal radius; vertical radius). Front and back panels show two bulges either side of a soft
# centre notch, so four bulges sit on the diagonals. The back one on Vie's right is the tail
# (side panel and hero: the bottom trails back, the lowest point is at the back).
LOBES = [
    (-44, 0.240, 0.120, 0.160, 0.122),   # front, Vie's left: broad and low, flatter than round
    (-136, 0.240, 0.120, 0.160, 0.122),  # front, Vie's right
    (52, 0.235, 0.118, 0.160, 0.124),    # back, Vie's left
    (126, 0.255, 0.115, 0.168, 0.130),   # back, Vie's right: the tail
]
K_LOBE = 0.14
K_LOBE_PAIR = 0.08   # lobe to lobe: keeps the notches between them
# Arms: a round cone from inside the body to the paw (front panel: paws at mid height reach
# 0.58 H from the centre line; hero: round paws, palm forward). The paw end is a sphere.
# The concept arms are short, thick and round, fused along a long soft shoulder (side panel: a
# large round disc on the flank, centre at about 0.40 H).
# V5: a slimmer root and a rounder paw that sits mostly outside the body, so a soft concave
# turn shows above and below the arm and the paw reads as a small limb, not a swelling of the flank.
ARM_A, ARM_RA = (0.260, -0.030, 0.390), 0.085   # root, inside the body
ARM_B, ARM_RB = (0.475, -0.055, 0.375), 0.105   # paw centre: tip at about 0.58 m
K_ARM = 0.060                                   # shoulder fillet

# Quad cage: a cube-sphere (six 14 x 14 grids) fitted to the SDF, then two short arm tubes.
SEGMENTS = 56          # cage vertices around the body; multiple of 4
BANDS = 14             # face bands between the top and bottom cap grids
CENTRE = (0.0, 0.0, 0.45)
HOLE_M = 5             # each arm replaces a 5 x 5 block of body faces: 20-vertex arm rings
HOLE_R = 0.160         # radius of the ring where the arm joins the body
ARM_RING_GAP = 0.020   # first arm ring, outside the body surface along the arm axis
ARM_PERP = (0.0, 0.30, 0.60, 0.88)   # rings cut across the arm, spread from the gap to half a paw radius past the paw centre
ARM_CAP_EL = 40.0      # last ring and the tip grid: rays from the paw centre within this angle of the arm axis
RELAX_ITERS = 60

# Face (front panel enlarged; hero for the depth cues), front-view coordinates (x, z) after grounding.
# V4: eyes higher and wider apart (concept: centres at 0.205 H from the middle, 0.657 H up).
EYE_X, EYE_Z, EYE_A, EYE_B = 0.195, 0.622, 0.095, 0.116
EYE_BULGE, EYE_LIFT = 0.020, 0.0008     # a domed lens, edge almost flush with the skin
# Sparkles: offset x, z from the eye centre, half width, half height. V4: soft-edged (alpha mask),
# a little larger so the solid core matches the concept, and tinted lavender white.
HL_BIG = (0.028, 0.040, 0.037, 0.035)
HL_SMALL = (-0.036, -0.046, 0.016, 0.016)
HL_COLOR = "F4EEFF"
HL_EMISSION = 0.30
HL_BASE = "DDD3EC"   # lit base under the emission: a soft cream-lavender dot, not a blown-out white
MOUTH_Z, MOUTH_A, MOUTH_B = 0.502, 0.056, 0.060
MOUTH_TOP_FLAT = 0.30     # top half of the D shape is squashed to this
MOUTH_SMILE = 0.26        # corners lift
BLUSH_X, BLUSH_Z, BLUSH_A, BLUSH_B = 0.285, 0.497, 0.078, 0.054
BLUSH_ALPHA = 1.0
BLUSH_FALLOFF_START = 0.12  # mask is solid inside this radius, then fades softly
SOFTDOT_FALLOFF_START = 0.55

# Paw pads on the front of the paw sphere: offset across, offset along the arm, half sizes.
PAD_MAIN = (0.0, -0.010, 0.029, 0.025)
PAD_TOES = [(-0.033, 0.029, 0.0125, 0.0137), (0.0, 0.043, 0.0125, 0.0137), (0.033, 0.029, 0.0125, 0.0137)]


def log(*a):
    print("[vie_build]", *a)
    sys.stdout.flush()


def lin(hexs):
    c = [int(hexs[i:i + 2], 16) / 255.0 for i in (0, 2, 4)]
    return tuple(x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in c) + (1.0,)


def srgb(hexs):
    return tuple(int(hexs[i:i + 2], 16) / 255.0 for i in (0, 2, 4)) + (1.0,)


def smoothstep(e0, e1, x):
    t = min(1.0, max(0.0, (x - e0) / (e1 - e0)))
    return t * t * (3 - 2 * t)


def cap_grid(n):
    """Square grid of n x n quads mapped onto the unit disk. Returns {(row, col): (x, y)} and the
    perimeter in traversal order (4n vertices)."""
    xy = {}
    for r in range(n + 1):
        for c in range(n + 1):
            u, v = 2 * c / n - 1, 1 - 2 * r / n
            xy[(r, c)] = (u * math.sqrt(max(0.0, 1 - v * v / 2)), v * math.sqrt(max(0.0, 1 - u * u / 2)))
    per = ([(0, c) for c in range(n + 1)] + [(r, n) for r in range(1, n + 1)]
           + [(n, c) for c in range(n - 1, -1, -1)] + [(r, 0) for r in range(n - 1, 0, -1)])
    return xy, per


# ---------------------------------------------------------------- SDF sculpt
# Signed distance: negative inside, positive outside. All functions take an (N, 3) array.

def sd_ellipsoid(p, c, r):
    """Approximate ellipsoid distance (Quilez): exact on the surface, good near it."""
    r = np.asarray(r)
    q = (p - np.asarray(c)) / r
    k0 = np.linalg.norm(q, axis=1)
    k1 = np.linalg.norm(q / r, axis=1)
    return k0 * (k0 - 1.0) / np.maximum(k1, 1e-9)


def sd_round_cone(p, a, b, r1, r2):
    """Exact distance to a cone with rounded ends: sphere r1 at a, sphere r2 at b (Quilez)."""
    a, b = np.asarray(a), np.asarray(b)
    ba = b - a
    l2 = ba @ ba
    rr = r1 - r2
    a2 = l2 - rr * rr
    il2 = 1.0 / l2
    pa = p - a
    y = pa @ ba
    z = y - l2
    xv = pa * l2 - y[:, None] * ba
    x2 = np.sum(xv * xv, axis=1)
    y2 = y * y * l2
    z2 = z * z * l2
    k = np.sign(rr) * rr * rr * x2
    out = (np.sqrt(np.maximum(x2 * a2 * il2, 0.0)) + y * rr) * il2 - r1
    out = np.where(np.sign(y) * a2 * y2 < k, np.sqrt(x2 + y2) * il2 - r1, out)
    out = np.where(np.sign(z) * a2 * z2 > k, np.sqrt(x2 + z2) * il2 - r2, out)
    return out


def smin(a, b, k):
    """Polynomial smooth minimum: a union whose crease is a round fillet of radius about k."""
    h = np.maximum(k - np.abs(a - b), 0.0) / k
    return np.minimum(a, b) - h * h * k * 0.25


def lobe_centres():
    out = []
    for az, dist, z, rh, rv in LOBES:
        t = math.radians(az)
        out.append(((dist * math.cos(t), dist * math.sin(t), z), (rh, rh, rv)))
    return out


def arm_ends(side):
    return (np.array((side * ARM_A[0], ARM_A[1], ARM_A[2])), np.array((side * ARM_B[0], ARM_B[1], ARM_B[2])))


def sdf_body(p):
    # The lobes first meet each other with a tight fillet, so the soft notches between them survive,
    # then the group joins the body with a wide one, so no crease shows above them.
    lobes = None
    for c, r in lobe_centres():
        e = sd_ellipsoid(p, c, r)
        lobes = e if lobes is None else smin(lobes, e, K_LOBE_PAIR)
    return smin(smin(sd_ellipsoid(p, *HEAD), sd_ellipsoid(p, *BASE), K_BASE), lobes, K_LOBE)


def sdf_full(p):
    d = sdf_body(p)
    for side in (1, -1):
        a, b = arm_ends(side)
        d = smin(d, sd_round_cone(p, a, b, ARM_RA, ARM_RB), K_ARM)
    return d


def sdf_grad(f, p, e=1e-4):
    g = np.empty_like(p)
    for i in range(3):
        d = np.zeros(3)
        d[i] = e
        g[:, i] = (f(p + d) - f(p - d)) / (2 * e)
    return g


def unit(v):
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-12)


def project(f, p, steps=4):
    """Newton steps onto the zero set: p -= f * grad / |grad|^2."""
    for _ in range(steps):
        v = f(p)
        g = sdf_grad(f, p)
        p = p - (v / np.maximum(np.sum(g * g, axis=1), 1e-12))[:, None] * g
    return p


def ray_surface(f, origins, dirs, tmax, n=160):
    """First crossing from inside to outside along each ray, refined by bisection. Rays that find
    no crossing stop at tmax."""
    origins = np.broadcast_to(np.asarray(origins, float), dirs.shape)
    lo = np.zeros(len(dirs))
    hi = np.full(len(dirs), tmax)
    found = np.zeros(len(dirs), bool)
    ts = np.linspace(0.0, tmax, n)
    for i in range(1, n):
        hit = (~found) & (f(origins + dirs * ts[i]) >= 0.0)
        lo[hit], hi[hit] = ts[i - 1], ts[i]
        found |= hit
    for _ in range(40):
        mid = 0.5 * (lo + hi)
        out = f(origins + dirs * mid[:, None]) >= 0.0
        hi = np.where(out, mid, hi)
        lo = np.where(out, lo, mid)
    return origins + dirs * hi[:, None]


# ---------------------------------------------------------------- quad cage

def edges_of(faces):
    e = set()
    for f in faces:
        for i in range(len(f)):
            a, b = f[i], f[(i + 1) % len(f)]
            e.add((min(a, b), max(a, b)))
    return np.array(sorted(e))


def relax(P, faces, f, iters, fixed=None, alpha=0.5):
    """Tangential Laplacian smoothing with reprojection onto the SDF: evens out the cage without
    leaving the surface."""
    E = edges_of(faces)
    deg = np.bincount(E.ravel(), minlength=len(P)).astype(float)
    move = deg > 0
    if fixed is not None:
        move &= ~fixed
    idx = np.nonzero(move)[0]
    for _ in range(iters):
        acc = np.zeros_like(P)
        np.add.at(acc, E[:, 0], P[E[:, 1]])
        np.add.at(acc, E[:, 1], P[E[:, 0]])
        L = acc[idx] / deg[idx, None] - P[idx]
        nrm = unit(sdf_grad(f, P[idx]))
        L -= nrm * np.sum(L * nrm, axis=1)[:, None]
        P[idx] = project(f, P[idx] + alpha * L, 2)
    return P


def limit_points(P, F, E, deg):
    """Catmull-Clark limit position of every cage vertex of a closed quad mesh:
    (n^2 V + 4 sum(edge neighbours) + sum(diagonal neighbours)) / (n (n + 5))."""
    se = np.zeros_like(P)
    np.add.at(se, E[:, 0], P[E[:, 1]])
    np.add.at(se, E[:, 1], P[E[:, 0]])
    sf = np.zeros_like(P)
    np.add.at(sf, F.ravel(), P[F[:, [2, 3, 0, 1]].ravel()])
    n = np.maximum(deg, 1)[:, None]
    return (n * n * P + 4 * se + sf) / (n * (n + 5))


def fit_limit(P, faces, f, iters=4):
    """Move each cage vertex so that its limit position (where Subdivision puts it) lies on the
    surface: a subdivided cage otherwise shrinks inside the form it was fitted to."""
    F = np.array(faces)
    E = edges_of(faces)
    deg = np.bincount(E.ravel(), minlength=len(P)).astype(float)
    used = deg > 0
    for _ in range(iters):
        V = limit_points(P, F, E, deg)
        d = f(V[used])
        P[used] -= d[:, None] * unit(sdf_grad(f, V[used]))
    return P


def build_body():
    n = SEGMENTS // 4
    _, per = cap_grid(n)
    S = len(per)

    def raw(rc):
        return 2 * rc[1] / n - 1, 1 - 2 * rc[0] / n

    cube = []

    def new(p):
        cube.append(p)
        return len(cube) - 1

    rings = [[new(raw(p) + (1 - 2 * k / BANDS,)) for p in per] for k in range(BANDS + 1)]
    cap_faces = []

    def cap(ring, h):
        ids = {p: ring[j] for j, p in enumerate(per)}
        for r in range(n + 1):
            for c in range(n + 1):
                if (r, c) not in ids:
                    ids[(r, c)] = new(raw((r, c)) + (h,))
        for r in range(n):
            for c in range(n):
                cap_faces.append((ids[(r, c)], ids[(r, c + 1)], ids[(r + 1, c + 1)], ids[(r + 1, c)]))

    cap(rings[0], 1.0)
    cap(rings[-1], -1.0)
    band = {(k, j): (rings[k][j], rings[k][(j + 1) % S], rings[k + 1][(j + 1) % S], rings[k + 1][j])
            for k in range(BANDS) for j in range(S)}

    # 1. rays from inside through a spherified cube, stretched to the body proportions
    c = np.array(cube, float)
    x, y, z = c[:, 0], c[:, 1], c[:, 2]
    sph = np.stack([x * np.sqrt(1 - y * y / 2 - z * z / 2 + y * y * z * z / 3),
                    y * np.sqrt(1 - z * z / 2 - x * x / 2 + z * z * x * x / 3),
                    z * np.sqrt(1 - x * x / 2 - y * y / 2 + x * x * y * y / 3)], axis=1)
    dirs = unit(sph * np.array((0.43, 0.39, 0.48)))
    P = ray_surface(sdf_body, np.array(CENTRE), dirs, 1.2)

    # 2. even the cage out on the body surface
    P = relax(P, cap_faces + list(band.values()), sdf_body, RELAX_ITERS)

    # 3. arm holes: the HOLE_M x HOLE_M band faces around the point where the arm axis leaves the body
    m, h = HOLE_M, HOLE_M // 2
    xym, perm = cap_grid(m)
    th0 = math.atan2(xym[perm[0]][1], xym[perm[0]][0])

    def grid_angle(rc):
        # angle of a grid vertex around the hole or the paw tip, 0 at the first perimeter vertex
        return th0 - math.atan2(xym[rc][1], xym[rc][0])

    holes, info = {}, {}
    for side in (1, -1):
        a, b = arm_ends(side)
        lo, hi = 0.0, 1.0
        for _ in range(50):
            mid = 0.5 * (lo + hi)
            if sdf_body((a + (b - a) * mid)[None])[0] < 0:
                lo = mid
            else:
                hi = mid
        entry = a + (b - a) * hi
        nrm = unit(sdf_grad(sdf_body, entry[None]))[0]
        best = min(((k, j) for k in range(h, BANDS - h) for j in range(S)),
                   key=lambda kj: np.linalg.norm(P[list(band[kj])].mean(0) - entry))
        holes[side] = best
        info[side] = (a, b, entry, nrm)
    hole_faces = {(k0 + dk, (j0 + dj) % S) for k0, j0 in holes.values()
                  for dk in range(-h, h + 1) for dj in range(-h, h + 1)}
    faces = cap_faces + [f for kj, f in band.items() if kj not in hole_faces]

    # 4. open each hole into a round ring of HOLE_R on the body surface, then relax around it
    fixed = np.zeros(len(P), bool)
    bounds = {}
    for side, (k0, j0) in holes.items():
        a, b, entry, nrm = info[side]
        rows = [k0 - h + d for d in range(m + 1)]
        cols = [(j0 - h + d) % S for d in range(m + 1)]
        B = [rings[rows[r]][cols[cc]] for r, cc in perm]
        e1 = P[B[0]] - entry
        e1 -= nrm * (e1 @ nrm)
        e1 /= np.linalg.norm(e1)
        e2 = np.cross(nrm, e1)
        v2 = P[B[2]] - entry
        s = 1 if math.atan2(v2 @ e2, v2 @ e1) > 0 else -1
        target = np.array([entry + HOLE_R * (math.cos(s * grid_angle(rc)) * e1 + math.sin(s * grid_angle(rc)) * e2)
                           for rc in perm])
        P[B] = project(sdf_body, target, 6)
        fixed[B] = True
        bounds[side] = (B, e1, e2, s)
    P = relax(P, faces, sdf_body, RELAX_ITERS, fixed=fixed)

    # 5. arms: rings of rays across the arm axis, then a ring and a tip grid of rays from the paw centre
    P = list(P)
    arms = {}
    nr = len(perm)
    for side in (1, -1):
        a, b, entry, nrm = info[side]
        B, e1, e2, s = bounds[side]
        d = unit(b - a)
        q = Vector(nrm).rotation_difference(Vector(d))
        f1, f2 = np.array(q @ Vector(e1)), np.array(q @ Vector(e2))

        def radial(rc):
            t = s * grid_angle(rc)
            return math.cos(t) * f1 + math.sin(t) * f2

        rad = np.array([radial(rc) for rc in perm])
        s0 = (entry - a) @ d + ARM_RING_GAP
        s1 = (b - a) @ d + 0.5 * ARM_RB
        prev = B
        missed = 0

        def add_ring(pts):
            ring = list(range(len(P), len(P) + nr))
            P.extend(pts)
            faces.extend((prev[i], prev[(i + 1) % nr], ring[(i + 1) % nr], ring[i]) for i in range(nr))
            return ring

        for u in ARM_PERP:
            pts = ray_surface(sdf_full, a + d * (s0 + (s1 - s0) * u), rad, 0.30)
            missed += int(np.sum(np.abs(sdf_full(pts)) > 1e-4))
            prev = add_ring(pts)
        el = math.radians(ARM_CAP_EL)
        prev = add_ring(ray_surface(sdf_full, b, unit(math.cos(el) * d + math.sin(el) * rad), 0.30))
        grid = {rc: prev[i] for i, rc in enumerate(perm)}
        for rc, (x, y) in xym.items():
            if rc in grid:
                continue
            e = el * math.hypot(x, y)
            ray = unit(math.cos(e) * d + math.sin(e) * radial(rc))[None]
            grid[rc] = len(P)
            P.append(ray_surface(sdf_full, b, ray, 0.30)[0])
        faces += [(grid[(r, cc)], grid[(r, cc + 1)], grid[(r + 1, cc + 1)], grid[(r + 1, cc)])
                  for r in range(m) for cc in range(m)]
        if missed:
            raise RuntimeError("arm rays missed the surface: %d" % missed)
        arms[side] = {"root": Vector(entry), "root_normal": Vector(nrm), "dir": Vector(d), "paw": Vector(b),
                      "paw_tangent": Vector(d)}
    P = np.array(P)

    # 6. the arms join with a fillet: body vertices settle on the full surface, then every vertex
    # is moved so that the subdivided surface (not the cage) lies on the sculpt
    body_ids = np.nonzero(np.bincount(edges_of(faces).ravel(), minlength=len(P))[:len(cube)] > 0)[0]
    P[body_ids] = project(sdf_full, P[body_ids], 4)
    P = fit_limit(P, faces, sdf_full)

    bm = bmesh.new()
    vs = [bm.verts.new(p) for p in P]
    for f in faces:
        bm.faces.new([vs[i] for i in f])
    loose = [v for v in bm.verts if not v.link_faces]
    bmesh.ops.delete(bm, geom=loose, context="VERTS")
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    me = bpy.data.meshes.new("CH_Vie_Body")
    bm.to_mesh(me)
    bm.free()
    ob = bpy.data.objects.new("CH_Vie_Body", me)
    log("body cage: holes", holes)
    return ob, arms


def measure(ob):
    """Silhouette widths of the subdivided body, as fractions of its height, against the concept."""
    bvh = bvh_of(ob)
    dg = bpy.context.evaluated_depsgraph_get()
    eo = ob.evaluated_get(dg)
    zs = [v.co.z for v in eo.to_mesh().vertices]
    eo.to_mesh_clear()
    z0, z1 = min(zs), max(zs)
    H = z1 - z0

    def extent(z, axis):
        other = 1 - axis
        best = [0.0, 0.0]
        for k in range(-60, 61):
            o = [0.0, 0.0, z]
            o[other] = k * 0.01
            for sgn, slot in ((1, 1), (-1, 0)):
                start = list(o)
                start[axis] = sgn * 2.0
                dvec = [0.0, 0.0, 0.0]
                dvec[axis] = -sgn
                loc, _, _, _ = bvh.ray_cast(Vector(start), Vector(dvec), 4.0)
                if loc is not None:
                    best[slot] = max(best[slot], sgn * loc[axis])
        return (best[0] + best[1]) / H

    top = [round(extent(z1 - f * H, 0), 3) for f in (0.05, 0.10, 0.15, 0.20, 0.30)]
    bot = [round(extent(z0 + f * H, 0), 3) for f in (0.05, 0.10, 0.15, 0.20, 0.25)]
    mid = [round(extent(z1 - f * H, 0), 3) for f in (0.35, 0.40, 0.45)]
    depth = [round(extent(z0 + f * H, 1), 3) for f in (0.15, 0.30, 0.45, 0.60, 0.75)]
    log("H %.3f  top widths %s (concept 0.39 0.57 0.67 0.76 0.87)" % (H, top))
    log("         mid widths %s (concept about 0.91)" % mid)
    log("         bottom widths %s (concept 0.62 0.72 0.785 0.835 0.873)" % bot)
    log("         side depths %s (target about 0.82)" % depth)
    return {"H": round(H, 4), "top_widths": top, "mid_widths": mid, "bottom_widths": bot, "side_depths": depth}


# ---------------------------------------------------------------- decals

def ray_hit(bvh, start, direction):
    loc, normal, _, _ = bvh.ray_cast(start, direction, 2.0)
    if loc is None:
        raise RuntimeError("decal ray missed the surface at %s" % (tuple(round(x, 3) for x in start),))
    if normal.dot(direction) > 0:
        normal = -normal
    return loc, normal


def decal(name, bvh, center, t1, t2, into, a, b, n, lift, bulge=0.0, power=0.5, shape=None, color_fn=None):
    """Quad-disk decal fitted to a surface. center is a point on or near the surface, t1/t2 span the
    decal, rays travel along `into`. Height above the surface = lift + bulge * (1 - rho^2)^power."""
    xy, _ = cap_grid(n)
    bm = bmesh.new()
    uv = bm.loops.layers.uv.new("UVMap")
    ids, coords = {}, {}
    for rc, (x, y) in xy.items():
        sx, sy = shape(x, y) if shape else (x, y)
        p = center + t1 * (a * sx) + t2 * (b * sy)
        loc, nrm = ray_hit(bvh, p - into * 0.25, into)
        rho2 = min(1.0, x * x + y * y)
        h = lift + bulge * (1.0 - rho2) ** power
        ids[rc] = bm.verts.new(loc + nrm * h)
        coords[rc] = (x, y)
    for r in range(n):
        for c in range(n):
            quad = [(r, c), (r + 1, c), (r + 1, c + 1), (r, c + 1)]
            f = bm.faces.new([ids[q] for q in quad])
            for loop, q in zip(f.loops, quad):
                loop[uv].uv = (0.5 + 0.5 * coords[q][0], 0.5 + 0.5 * coords[q][1])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    # face the decal away from the surface (towards the ray origin)
    if bm.faces[0].normal.dot(-into) < 0:
        bmesh.ops.reverse_faces(bm, faces=bm.faces[:])
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    if color_fn:
        attr = me.color_attributes.new("Col", "BYTE_COLOR", "POINT")
        order = list(xy.keys())
        for i, rc in enumerate(order):
            attr.data[i].color_srgb = color_fn(*coords[rc])
    return me


def join_meshes(name, meshes):
    bm = bmesh.new()
    for me in meshes:
        bm.from_mesh(me)
        bpy.data.meshes.remove(me)
    out = bpy.data.meshes.new(name)
    bm.to_mesh(out)
    bm.free()
    return out


def make_object(name, me, coll, origin=None, parent=None):
    if origin is not None:
        me.transform(Matrix.Translation(-origin))
    ob = bpy.data.objects.new(name, me)
    if origin is not None:
        ob.location = origin
    coll.objects.link(ob)
    for p in me.polygons:
        p.use_smooth = True
    if parent is not None:
        ob.parent = parent
        ob.matrix_parent_inverse = parent.matrix_world.inverted()
    return ob


def bvh_of(ob):
    dg = bpy.context.evaluated_depsgraph_get()
    bpy.context.view_layer.update()
    eo = ob.evaluated_get(dg)
    me = eo.to_mesh()
    mw = ob.matrix_world
    verts = [mw @ v.co for v in me.vertices]
    polys = [tuple(p.vertices) for p in me.polygons]
    eo.to_mesh_clear()
    return BVHTree.FromPolygons(verts, polys)


# ---------------------------------------------------------------- materials

def principled(name, color=None, **inputs):
    m = bpy.data.materials.new(name)
    if bpy.app.version < (5, 0, 0):
        m.use_nodes = True
    nt = m.node_tree
    bsdf = next(nd for nd in nt.nodes if nd.type == "BSDF_PRINCIPLED")
    if color is not None:
        bsdf.inputs["Base Color"].default_value = color
    for k, v in inputs.items():
        bsdf.inputs[k].default_value = v
    return m, nt, bsdf


def alpha_textured(m, nt, b, img, gain=1.0):
    """Alpha from a mask texture (UV of the decal), blended over what lies behind."""
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = img
    tex.location = (-500, 0)
    mul = nt.nodes.new("ShaderNodeMath")
    mul.operation = "MULTIPLY"
    mul.inputs[1].default_value = gain
    mul.location = (-250, -100)
    nt.links.new(tex.outputs["Alpha"], mul.inputs[0])
    nt.links.new(mul.outputs[0], b.inputs["Alpha"])
    if hasattr(m, "surface_render_method"):
        m.surface_render_method = "BLENDED"
    elif hasattr(m, "blend_method"):
        m.blend_method = "BLEND"


def build_materials(blush_img, dot_img):
    mats = {}
    m, nt, b = principled("M_Vie_Body", lin(BODY), **{
        # V4: velvety jelly (concept). A rough, soft base so the form shades in broad gradients,
        # a thin, blurred coat for the faint jelly gloss, and a strong sheen for the velvet rim
        # light at grazing angles. All of it maps to glTF (roughness, clearcoat, sheen).
        "Roughness": 0.55, "Specular IOR Level": 0.35,
        "Coat Weight": 0.12, "Coat Roughness": 0.35,
        "Sheen Weight": 0.80, "Sheen Roughness": 0.35, "Sheen Tint": lin(HIGHLIGHT)})
    mats["body"] = m

    # V4: the eyes stay glossy lenses, but the coat is softer (V3 1.0 / 0.06 gave a hard,
    # mirror-like reflection on top of the sparkles).
    m, nt, b = principled("M_Vie_Dark", None, **{"Roughness": 0.32, "Specular IOR Level": 0.30,
                                                  "Coat Weight": 0.55, "Coat Roughness": 0.20})
    vc = nt.nodes.new("ShaderNodeVertexColor")
    vc.layer_name = "Col"
    vc.location = (-300, 200)
    nt.links.new(vc.outputs["Color"], b.inputs["Base Color"])
    mats["dark"] = m

    mats["pink"] = principled("M_Vie_Pink", lin(BLUSH), **{"Roughness": 0.45})[0]

    # V4: soft sparkles: lavender white, lower emission, soft edge from the dot mask
    m, nt, b = principled("M_Vie_Highlight", lin(HL_BASE), **{
        "Roughness": 1.0, "Emission Color": lin(HL_COLOR), "Emission Strength": HL_EMISSION})
    alpha_textured(m, nt, b, dot_img)
    mats["highlight"] = m

    m, nt, b = principled("M_Vie_Blush", lin(BLUSH), **{"Roughness": 0.5})
    alpha_textured(m, nt, b, blush_img, BLUSH_ALPHA)
    mats["blush"] = m
    return mats


def radial_mask(name, path, size, falloff_start):
    """White texture whose alpha is 1 inside falloff_start and fades smoothly to 0 at the edge."""
    img = bpy.data.images.new(name, size, size, alpha=True)
    ys, xs = np.mgrid[0:size, 0:size]
    u = (xs + 0.5) / size * 2 - 1
    v = (ys + 0.5) / size * 2 - 1
    rho = np.sqrt(u * u + v * v)
    x = np.clip((rho - falloff_start) / (1.0 - falloff_start), 0, 1)
    px = np.ones((size, size, 4), np.float32)
    px[..., 3] = 1.0 - x * x * (3 - 2 * x)
    img.pixels.foreach_set(px.ravel())
    img.alpha_mode = "STRAIGHT"
    os.makedirs(os.path.dirname(path), exist_ok=True)
    img.filepath_raw = path
    img.file_format = "PNG"
    img.save()
    return img


def assign(ob, mat):
    ob.data.materials.clear()
    ob.data.materials.append(mat)


# ---------------------------------------------------------------- stats

def stats(objs):
    dg = bpy.context.evaluated_depsgraph_get()
    rows, total = [], {"verts": 0, "faces": 0, "tris": 0}
    for ob in objs:
        eo = ob.evaluated_get(dg)
        me = eo.to_mesh()
        tris = sum(len(p.vertices) - 2 for p in me.polygons)
        quads = sum(1 for p in me.polygons if len(p.vertices) == 4)
        row = {"object": ob.name, "verts": len(me.vertices), "faces": len(me.polygons), "quads": quads,
               "tris": tris, "materials": [m.name for m in ob.data.materials if m]}
        eo.to_mesh_clear()
        cage = ob.data
        row["cage_faces"] = len(cage.polygons)
        rows.append(row)
        for k in total:
            total[k] += row[k]
    body = bpy.data.objects["CH_Vie_Body"]
    bm = bmesh.new()
    bm.from_mesh(body.data)
    nonmanifold = sum(1 for e in bm.edges if not e.is_manifold)
    valence = {}
    for v in bm.verts:
        valence[len(v.link_edges)] = valence.get(len(v.link_edges), 0) + 1
    tri_or_ngon = sum(1 for f in bm.faces if len(f.verts) != 4)
    bm.free()
    lo = Vector((1e9, 1e9, 1e9))
    hi = -lo
    for ob in objs:
        eo = ob.evaluated_get(dg)
        for c in eo.bound_box:
            p = eo.matrix_world @ Vector(c)
            lo = Vector(map(min, lo, p))
            hi = Vector(map(max, hi, p))
    return {
        "objects": rows, "total": total,
        "body_cage": {"faces": len(body.data.polygons), "non_quads": tri_or_ngon,
                      "non_manifold_edges": nonmanifold, "vertex_valence": valence},
        "materials": sorted(m.name for m in bpy.data.materials if m.users),
        "images": [{"name": i.name, "size": list(i.size), "file": i.filepath} for i in bpy.data.images if i.users],
        "bbox_min": [round(x, 4) for x in lo], "bbox_max": [round(x, 4) for x in hi],
        "size_xyz": [round(x, 4) for x in (hi - lo)],
    }


# ---------------------------------------------------------------- build

def main(args):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.unit_settings.system = "METRIC"
    scene.unit_settings.scale_length = 1.0
    coll = bpy.data.collections.new("LOW")
    scene.collection.children.link(coll)

    body, arms = build_body()
    coll.objects.link(body)
    for p in body.data.polygons:
        p.use_smooth = True
    sub = body.modifiers.new("Subdivision", "SUBSURF")
    sub.levels = 1
    sub.render_levels = 1
    sub.uv_smooth = "PRESERVE_BOUNDARIES"

    # UVs on the cage, for later bakes
    bpy.context.view_layer.objects.active = body
    body.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(66), island_margin=0.02)
    bpy.ops.object.mode_set(mode="OBJECT")
    body.select_set(False)

    # ground the hem: lowest evaluated point at z = 0
    bpy.context.view_layer.update()
    dg = bpy.context.evaluated_depsgraph_get()
    eo = body.evaluated_get(dg)
    zmin = min(v.co.z for v in eo.to_mesh().vertices)
    eo.to_mesh_clear()
    body.data.transform(Matrix.Translation((0, 0, -zmin)))
    for a in arms.values():
        for k in ("root", "paw"):
            a[k].z -= zmin
    log("grounded by %.4f" % -zmin)
    shape = measure(body)

    bvh_body = bvh_of(body)
    X, Y, Z = Vector((1, 0, 0)), Vector((0, 1, 0)), Vector((0, 0, 1))

    tex_path = os.path.join(ASSET_DIR, "textures", "T_Vie_BlushMask.png")
    blush_img = radial_mask("T_Vie_BlushMask", tex_path, 128, BLUSH_FALLOFF_START)
    dot_path = os.path.join(ASSET_DIR, "textures", "T_Vie_SoftDot.png")
    dot_img = radial_mask("T_Vie_SoftDot", dot_path, 64, SOFTDOT_FALLOFF_START)
    mats = build_materials(blush_img, dot_img)
    assign(body, mats["body"])

    dark, glow, rim_c = srgb(EYES), srgb(EYE_GLOW), srgb(EYE_RIM)

    def eye_color(x, y):
        # V3 depth cues (hero): a darker outer ring, the eye colour in the middle and a lighter
        # crescent low in the eye, as if light passed through a lens and lit the far side.
        rho = min(1.0, math.hypot(x, y))
        rim = smoothstep(0.62, 0.98, rho)
        k = 0.95 * smoothstep(-0.05, -0.80, y) * smoothstep(0.98, 0.55, rho)
        base = tuple(dark[i] + (rim_c[i] - dark[i]) * rim for i in range(3))
        return tuple(base[i] + (glow[i] - base[i]) * k for i in range(3)) + (1.0,)

    for side, suffix in ((1, "L"), (-1, "R")):
        c = Vector((side * EYE_X, -1.0, EYE_Z))
        me = decal("CH_Vie_Eye." + suffix, bvh_body, c, X, Z, Y, EYE_A, EYE_B, 12,
                   EYE_LIFT, EYE_BULGE, 0.5, color_fn=eye_color)
        centre = sum((v.co for v in me.vertices), Vector()) / len(me.vertices)
        eye = make_object("CH_Vie_Eye." + suffix, me, coll, origin=centre)
        assign(eye, mats["dark"])
        bpy.context.view_layer.update()
        bvh_eye = bvh_of(eye)
        parts = []
        for dx, dz, a, b in (HL_BIG, HL_SMALL):
            hc = Vector((side * EYE_X + dx, -1.0, EYE_Z + dz))
            parts.append(decal("hl", bvh_eye, hc, X, Z, Y, a, b, 4, 0.0009, 0.0012, 0.5))
        me = join_meshes("CH_Vie_EyeHighlight." + suffix, parts)
        hl = make_object("CH_Vie_EyeHighlight." + suffix, me, coll, origin=centre, parent=eye)
        assign(hl, mats["highlight"])

    def mouth_shape(x, y):
        yy = y if y < 0 else y * MOUTH_TOP_FLAT
        return x, yy + MOUTH_SMILE * x * x

    mc = Vector((0.0, -1.0, MOUTH_Z))
    me = decal("CH_Vie_Mouth", bvh_body, mc, X, Z, Y, MOUTH_A, MOUTH_B, 8, 0.0012,
               shape=mouth_shape, color_fn=lambda x, y: dark)
    mcentre = sum((v.co for v in me.vertices), Vector()) / len(me.vertices)
    mouth = make_object("CH_Vie_Mouth", me, coll, origin=mcentre)
    assign(mouth, mats["dark"])
    bpy.context.view_layer.update()
    bvh_mouth = bvh_of(mouth)
    tc = Vector((0.0, -1.0, MOUTH_Z - 0.55 * MOUTH_B))
    me = decal("CH_Vie_Tongue", bvh_mouth, tc, X, Z, Y, 0.50 * MOUTH_A, 0.36 * MOUTH_B, 6, 0.0007)
    tongue = make_object("CH_Vie_Tongue", me, coll, origin=mcentre, parent=mouth)
    assign(tongue, mats["pink"])

    for side, suffix in ((1, "L"), (-1, "R")):
        c = Vector((side * BLUSH_X, -1.0, BLUSH_Z))
        me = decal("CH_Vie_Blush." + suffix, bvh_body, c, X, Z, Y, BLUSH_A, BLUSH_B, 6, 0.0018)
        centre = sum((v.co for v in me.vertices), Vector()) / len(me.vertices)
        assign(make_object("CH_Vie_Blush." + suffix, me, coll, origin=centre), mats["blush"])

    for side, suffix in ((1, "L"), (-1, "R")):
        arm = arms[side]
        tdir = arm["paw_tangent"]
        palm = Vector((0, -1, 0))
        palm = (palm - tdir * palm.dot(tdir)).normalized()     # forward-facing side of the paw
        t1 = tdir.cross(palm).normalized()
        if t1.x * side < 0:
            t1 = -t1
        parts = []
        for ox, oy, a, b in [PAD_MAIN] + PAD_TOES:
            pc = arm["paw"] + t1 * ox + tdir * oy
            parts.append(decal("pad", bvh_body, pc, t1, tdir, -palm, a, b, 4, 0.0008, 0.0035, 0.6))
        me = join_meshes("CH_Vie_PawPads." + suffix, parts)
        centre = sum((v.co for v in me.vertices), Vector()) / len(me.vertices)
        assign(make_object("CH_Vie_PawPads." + suffix, me, coll, origin=centre), mats["pink"])

    # rig-planning markers live in custom properties, not as extra objects
    body["vie_arm_root_L"] = list(arms[1]["root"])
    body["vie_arm_root_R"] = list(arms[-1]["root"])
    body["vie_paw_L"] = list(arms[1]["paw"])
    body["vie_paw_R"] = list(arms[-1]["paw"])
    body["vie_arm_normal_L"] = list(arms[1]["root_normal"])
    body["vie_arm_normal_R"] = list(arms[-1]["root_normal"])
    body["vie_arm_dir_L"] = list(arms[1]["dir"])
    body["vie_arm_dir_R"] = list(arms[-1]["dir"])

    bpy.context.view_layer.update()
    objs = sorted(coll.objects, key=lambda o: o.name)
    st = stats(objs)
    st["blender"] = bpy.app.version_string
    st["version"] = VERSION
    st["silhouette_vs_concept"] = shape
    log("TOTAL", st["total"])
    for r in st["objects"]:
        log("  %-24s verts %5d faces %5d tris %5d" % (r["object"], r["verts"], r["faces"], r["tris"]))
    log("body cage", st["body_cage"])
    log("size", st["size_xyz"])

    out = os.path.abspath(args.out)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    if os.path.exists(out):
        os.remove(out)
    bpy.ops.wm.save_as_mainfile(filepath=out, compress=True)
    blush_img.filepath = bpy.path.relpath(tex_path)
    dot_img.filepath = bpy.path.relpath(dot_path)
    bpy.ops.wm.save_as_mainfile(filepath=out, compress=True)
    for extra in (out + "1",):
        if os.path.exists(extra):
            os.remove(extra)
    log("saved", out)
    if args.stats:
        os.makedirs(os.path.dirname(os.path.abspath(args.stats)), exist_ok=True)
        with open(args.stats, "w", encoding="utf-8") as f:
            json.dump(st, f, indent=2)
        log("stats", args.stats)


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser()
    p.add_argument("--out", default=os.path.join(ASSET_DIR, "CH_Vie_master.blend"))
    p.add_argument("--stats", default="")
    main(p.parse_args(argv))
