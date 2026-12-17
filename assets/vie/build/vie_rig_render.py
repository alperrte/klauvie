"""
CH_Vie rig review (KL-014B). Opens CH_Vie_rig.blend read-only (never saves it) and writes real Blender
renders and sheets to design/vie-3d/review/rig/:

  A rig_overview.png       armature over the body (front, side), control regions, weight paint per bone
  B expression_sheet.png   the 9 EXP_* actions: same camera, light and scale, plus a face close-up each
  C pose_sheet.png         the POSE_* actions; the window poses use a temporary plain panel (not the popup)
  D deformation_sheet.png  DEFORM_* front and side, the neutral outline drawn over each, volume and
                           surface checks in deform_metrics.json
  E rig_motion.mp4         MOTION_* (blink, wave, squash/stretch, gaze, mouth shapes), 30 fps
  contact                  every action at frame 1 (working sheet, not a deliverable)

  blender --background --factory-startup --offline-mode \
      --python assets/vie/build/vie_rig_render.py -- --out design/vie-3d/review/rig [--sheets A,B,C,D,E]
"""
import argparse
import importlib.util
import json
import math
import os
import shutil
import sys

import bpy
import numpy as np
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree

HERE = os.path.dirname(os.path.abspath(__file__))
ASSET_DIR = os.path.dirname(HERE)


def load_mod(name):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, name + ".py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


vr = load_mod("vie_render")
PANEL_BG = "F7F5F9"


def log(*a):
    print("[vie_rig_render]", *a)
    sys.stdout.flush()


# ---------------------------------------------------------------- scene state

def use_action(arm, name, frame=1):
    ad = arm.animation_data
    act = bpy.data.actions[name]
    ad.action = act
    if getattr(ad, "action_slot", "n/a") is None and len(act.slots):
        ad.action_slot = act.slots[0]
    bpy.context.scene.frame_set(frame)
    bpy.context.view_layer.update()


def meshes():
    return [o for o in bpy.data.objects if o.type == "MESH" and o.name.startswith("CH_Vie_")]


def evaluated_coords(ob, dg):
    ev = ob.evaluated_get(dg)
    me = ev.to_mesh()
    co = np.empty(len(me.vertices) * 3)
    me.vertices.foreach_get("co", co)
    co = co.reshape(-1, 3)
    mw = np.array(ev.matrix_world)
    co = co @ mw[:3, :3].T + mw[:3, 3]
    me.calc_loop_triangles()
    tri = np.empty(len(me.loop_triangles) * 3, np.int64)
    me.loop_triangles.foreach_get("vertices", tri)
    ev.to_mesh_clear()
    return co, tri.reshape(-1, 3)


def tri_geom(co, tri):
    a, b, c = co[tri[:, 0]], co[tri[:, 1]], co[tri[:, 2]]
    n = np.cross(b - a, c - a)
    vol = float(np.einsum("ij,ij->i", a, np.cross(b, c)).sum() / 6.0)
    return vol, n


# ---------------------------------------------------------------- temporary geometry

def temp_mesh(name, verts, faces, color, coll):
    me = bpy.data.meshes.new(name)
    me.from_pydata([tuple(v) for v in verts], [], faces)
    ob = bpy.data.objects.new(name, me)
    ob.color = color
    coll.objects.link(ob)
    return ob


def octahedron(head, tail, width):
    d = tail - head
    L = d.length
    y = d.normalized()
    x = y.orthogonal().normalized()
    z = y.cross(x)
    w = min(width, 0.1 * L) if L > 0 else width
    m = head + y * (0.2 * L)
    v = [head, m + x * w, m + z * w, m - x * w, m - z * w, tail]
    f = [(0, 1, 2), (0, 2, 3), (0, 3, 4), (0, 4, 1), (5, 2, 1), (5, 3, 2), (5, 4, 3), (5, 1, 4)]
    return v, f


def panel_box(arm, frame=None):
    """The review panel the action stores (vie_panel, armature space) at this frame, or None."""
    act = arm.animation_data.action
    if act is None or "vie_panel" not in act:
        return None
    rows = np.array(act["vie_panel"], float).reshape(-1, 4)
    f = bpy.context.scene.frame_current if frame is None else frame
    cx, yb, zt = (float(np.interp(f, rows[:, 0], rows[:, k])) for k in (1, 2, 3))
    hw, t, zb = act["vie_panel_size"]
    return np.array((cx - hw, yb - t, zb)), np.array((cx + hw, yb, zt))


def box_sdf(P, box):
    lo, hi = box
    q = np.abs(P - (lo + hi) / 2) - (hi - lo) / 2
    return np.linalg.norm(np.maximum(q, 0), axis=1) + np.minimum(q.max(axis=1), 0)


def window_panel(coll, arm):
    """Plain stand-in for the notification window (temporary, never saved), placed where the action's
    vie_panel data puts it; the rig solves the paws onto its top edge, the panel does not follow the paws."""
    box = panel_box(arm)
    if box is None:
        return None
    (x0, y0, z0), (x1, y1, z1) = box
    V = [(x0, y1, z0), (x1, y1, z0), (x1, y0, z0), (x0, y0, z0),
         (x0, y1, z1), (x1, y1, z1), (x1, y0, z1), (x0, y0, z1)]
    F = [(0, 1, 2, 3), (4, 7, 6, 5), (0, 4, 5, 1), (1, 5, 6, 2), (2, 6, 7, 3), (3, 7, 4, 0)]
    ob = temp_mesh("TMP_window", V, F, (1, 1, 1, 1), coll)
    mat = bpy.data.materials.get("TMP_window") or bpy.data.materials.new("TMP_window")
    mat.diffuse_color = (0.97, 0.96, 0.98, 1)
    if bpy.app.version < (5, 0, 0):
        mat.use_nodes = True
    bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    bsdf.inputs["Base Color"].default_value = (0.93, 0.92, 0.95, 1)
    bsdf.inputs["Roughness"].default_value = 0.6
    ob.data.materials.append(mat)
    return ob


# ---------------------------------------------------------------- folds, contact and clearance

def neighbourhoods(nv, tri, rings=3, cap=64):
    adj = [set() for _ in range(nv)]
    for a, b, c in tri:
        adj[a].update((b, c))
        adj[b].update((a, c))
        adj[c].update((a, b))
    out = np.full((nv, cap), -1, np.int64)
    for v in range(nv):
        seen, front = {v}, {v}
        for _ in range(rings):
            front = set().union(*(adj[u] for u in front)) - seen
            seen |= front
        s = sorted(seen)[:cap]
        out[v, :len(s)] = s
    return out


def local_rotations(rest, posed, nbr):
    """Best-fit rotation (Kabsch) of every vertex's 3-ring neighbourhood from rest to pose."""
    m = nbr >= 0
    idx = np.where(m, nbr, 0)
    X, Y = rest[idx], posed[idx]
    w = m[..., None].astype(float)
    cx, cy = (X * w).sum(1) / w.sum(1), (Y * w).sum(1) / w.sum(1)
    X, Y = (X - cx[:, None]) * w, (Y - cy[:, None]) * w
    U, _, Vt = np.linalg.svd(np.einsum("nki,nkj->nij", X, Y))
    d = np.sign(np.linalg.det(np.einsum("nji,nkj->nik", Vt, U)))
    D = np.zeros((len(rest), 3, 3))
    D[:, 0, 0] = D[:, 1, 1] = 1
    D[:, 2, 2] = d
    return np.einsum("nji,njk,nlk->nil", Vt, D, U)


def folds(rest, posed, tri, nbr):
    """Inverted triangles. A triangle is folded when at least 2 of its corners see its posed normal point
    against the rest normal carried by the corner's local rotation; a paw that turns rigidly is not a fold.
    Returns (folded count, the old count against the unrotated rest normal, folded mask)."""
    n0, n1 = tri_geom(rest, tri)[1], tri_geom(posed, tri)[1]
    old = int((np.einsum("ij,ij->i", n0, n1) < 0).sum())
    R = local_rotations(rest, posed, nbr)
    votes = np.zeros(len(tri))
    for k in range(3):
        votes += np.einsum("ij,ij->i", np.einsum("nij,nj->ni", R[tri[:, k]], n0), n1) < 0
    mask = votes >= 2
    return int(mask.sum()), old, mask


def group_weight(ob, name):
    gi = ob.vertex_groups.get(name)
    w = np.zeros(len(ob.data.vertices))
    if gi is None:
        return w
    for v in ob.data.vertices:
        for g in v.groups:
            if g.group == gi.index:
                w[v.index] = g.weight
    return w


_CACHE = {}


def region_masks(body):
    if "masks" not in _CACHE:
        paw = {s: group_weight(body, "DEF-paw." + s) for s in "LR"}
        reach = sum(paw.values()) + sum(group_weight(body, "DEF-arm." + s) for s in "LR")
        _CACHE["masks"] = {"rigid": {s: paw[s] > 0.98 for s in "LR"}, "torso": reach < 0.02}
    return _CACHE["masks"]


def paw_points(body, co, dg):
    m = region_masks(body)["rigid"]
    return {s: np.vstack([co[m[s]], evaluated_coords(bpy.data.objects["CH_Vie_PawPads." + s], dg)[0]]) for s in "LR"}


def paw_clearance(body, co, tri, pts):
    """Signed distance (m) of each rigid paw to the torso skin (arm and paw skin left out): < 0 = inside.
    The torso surface has an open rim where the arm skin was left out; a point whose nearest face lies on that
    rim has no trustworthy inside/outside sign, so it is not counted (None = every point was nearest the rim,
    as at rest where the paw hangs beside the arm root)."""
    torso = region_masks(body)["torso"]
    inside = torso[tri].all(axis=1)
    keep = tri[inside]
    open_v = np.zeros(len(co), bool)
    open_v[tri[~inside].ravel()] = True
    rim = open_v[keep].any(axis=1)
    bvh = BVHTree.FromPolygons([Vector(p) for p in co], [tuple(t) for t in keep])
    out = {}
    for s, P in pts.items():
        d = []
        for p in P:
            loc, nrm, fi, dist = bvh.find_nearest(Vector(p))
            if not rim[fi]:
                d.append(dist if (Vector(p) - loc).dot(nrm) >= 0 else -dist)
        out[s] = float(min(d)) if d else None
    return out


def window_metrics(arm):
    """Paw-to-panel gap per paw (min signed distance of the rigid paw, 0 = touching, < 0 = inside) and the
    deepest point of the whole character inside the panel (paws included), in metres."""
    box = panel_box(arm)
    if box is None:
        return None
    dg = bpy.context.evaluated_depsgraph_get()
    body = bpy.data.objects["CH_Vie_Body"]
    co, _ = evaluated_coords(body, dg)
    pts = paw_points(body, co, dg)
    deepest = min(float(box_sdf(evaluated_coords(o, dg)[0], box).min()) for o in meshes())
    torso = float(box_sdf(co[region_masks(body)["torso"]], box).min())
    return {"paw_gap": {s: float(box_sdf(P, box).min()) for s, P in pts.items()}, "deepest_inside": deepest,
            "torso_clearance": torso, "panel": [list(map(float, box[0])), list(map(float, box[1]))]}


# ---------------------------------------------------------------- composition helpers

def outline(alpha, px=2):
    m = alpha > 0.5
    e = m.copy()
    for dy in range(-px, px + 1):
        for dx in range(-px, px + 1):
            e &= np.roll(np.roll(m, dy, 0), dx, 1)
    return m & ~e


def draw_mask(canvas, mask, x, y, hexs, opacity=0.9):
    h, w = mask.shape
    region = canvas[y:y + h, x:x + w]
    c = vr.rgb8(hexs)
    region[mask] = region[mask] * (1 - opacity) + c * opacity


def new_canvas(W, H):
    c = np.empty((H, W, 3), np.float32)
    c[:] = vr.rgb8(vr.SHEET_BG)
    return c


def put_label(canvas, labels, key, x, y, w):
    lab = labels[key]
    over_clip(canvas, lab, x, y, w)


def over_clip(canvas, img, x, y, w=None):
    h = min(img.shape[0], canvas.shape[0] - y)
    w = min(img.shape[1], canvas.shape[1] - x, w or img.shape[1])
    vr.over(canvas, img[:h, :w], x, y)


def panel(canvas, src_path, x, y, P, bg=PANEL_BG, ss=True):
    img = vr.load(src_path)
    if ss:
        img = vr.downsample2(img)
    vr.fill(canvas, x, y, P, P, bg)
    vr.over(canvas, img[:P, :P], x, y)
    return img


# ---------------------------------------------------------------- sheets

BONE_COLORS = {
    "DEF-body": "E0A458", "DEF-body_mid": "8FB8DE", "DEF-body_upper": "B58FD8",
    "DEF-lobe_front.L": "E36F6F", "DEF-lobe_front.R": "F0A3A3", "DEF-lobe_back.L": "D9C34C",
    "DEF-lobe_back.R": "EADB8C",
    "DEF-shoulder.L": "4DA88B", "DEF-shoulder_soft.L": "9BD3BF", "DEF-paw.L": "E46FB5",
    "DEF-shoulder.R": "4DA88B", "DEF-shoulder_soft.R": "9BD3BF", "DEF-paw.R": "E46FB5",
    "DEF-arm.L": "F29A4A", "DEF-arm.R": "F29A4A",
    "root": "6B6470",
}


def lin3(h):
    return np.array(vr.lin(h), np.float32)


def weights_of(ob):
    n = len(ob.data.vertices)
    names = [g.name for g in ob.vertex_groups]
    M = np.zeros((n, len(names)), np.float32)
    for v in ob.data.vertices:
        for g in v.groups:
            M[v.index, g.group] = g.weight
    return names, M


def set_vertex_colors(ob, rgb_lin):
    me = ob.data
    attr = me.color_attributes.get("RIGVIEW") or me.color_attributes.new("RIGVIEW", "FLOAT_COLOR", "POINT")
    cols = np.ones((len(me.vertices), 4), np.float32)
    cols[:, :3] = rgb_lin
    attr.data.foreach_set("color", cols.ravel())
    me.color_attributes.active_color = attr
    try:
        me.color_attributes.render_color_index = me.color_attributes.find("RIGVIEW")
    except Exception:
        pass


def ramp(w):
    stops = np.array([0.0, 0.25, 0.5, 0.75, 1.0])
    cols = np.array([lin3(h) for h in ("1F2A7A", "2E86C1", "41B36B", "F1C232", "D6402F")])
    out = np.empty((len(w), 3), np.float32)
    for i in range(3):
        out[:, i] = np.interp(w, stops, cols[:, i])
    return out


def sheet_A(out, arm, sc):
    body = bpy.data.objects["CH_Vie_Body"]
    use_action(arm, "REST")
    tmp = bpy.data.collections.new("TMP_bones")
    sc.collection.children.link(tmp)
    for b in arm.data.bones:
        v, f = octahedron(b.head_local, b.tail_local, 0.028 if b.name != "root" else 0.04)
        col = vr.rgb8(BONE_COLORS.get(b.name, "6B6470"))
        temp_mesh("TMP_" + b.name, v, f, (*[float(x) for x in col], 1.0), tmp)

    sc.render.engine = "BLENDER_WORKBENCH"
    sh = sc.display.shading
    sh.light = "STUDIO"
    sc.display.render_aa = "16"
    R = 880
    cams = {
        "front": vr.camera("A_Front", (0, 0, 0.49), 0, 0, ortho=1.42),
        "side": vr.camera("A_Side", (0, 0, 0.49), 90, 0, ortho=1.42),
        "tq": vr.camera("A_34", (0, 0, 0.47), -35, 14, lens=50, dist=2.35),
    }
    others = [o for o in meshes() if o != body]
    renders = {}

    def shot(key, cam, show_bones, show_body, color_type):
        for o in tmp.objects:
            o.hide_render = not show_bones
        body.hide_render = not show_body
        for o in others:
            o.hide_render = not show_body or color_type == "VERTEX" and not o.name.startswith("CH_Vie_PawPads")
        sh.color_type = color_type
        p = os.path.join(out, "_A_%s.png" % key)
        vr.render(cam, p, R)
        renders[key] = p

    # armature over the body (bones always in front, as Blender draws them with In Front)
    for o in others + [body]:
        o.color = (0.86, 0.82, 0.93, 1)
    for k in ("front", "side"):
        shot("body_" + k, cams[k], False, True, "OBJECT")
        shot("bones_" + k, cams[k], True, False, "OBJECT")

    # control regions: every bone's colour mixed by its weight
    names, M = weights_of(body)
    rgb = np.zeros((len(M), 3), np.float32)
    for j, n in enumerate(names):
        rgb += M[:, j:j + 1] * lin3(BONE_COLORS[n])
    set_vertex_colors(body, rgb)
    for o in others:
        if o.name.startswith("CH_Vie_PawPads"):
            pn = o.name[-1]
            set_vertex_colors(o, np.tile(lin3("C2407F" if pn else "C2407F"), (len(o.data.vertices), 1)))
    for k in ("front", "tq"):
        shot("regions_" + k, cams[k], False, True, "VERTEX")

    # weight paint per bone (left side; the right side mirrors)
    groups = [("DEF-body_upper",), ("DEF-body_mid",), ("DEF-body",), ("DEF-lobe_front.L", "DEF-lobe_back.L"),
              ("DEF-shoulder.L", "DEF-shoulder_soft.L"), ("DEF-arm.L",), ("DEF-paw.L",)]
    for o in others:
        if o.name.startswith("CH_Vie_PawPads"):
            o.hide_render = True
    for gset in groups:
        w = np.zeros(len(M), np.float32)
        for n in gset:
            if n in names:
                w += M[:, names.index(n)] * (0.5 if n.startswith("DEF-shoulder_soft") else 1.0)
        set_vertex_colors(body, ramp(np.clip(w, 0, 1)))
        cam = cams["tq"] if "lobe" not in gset[0] else vr.camera("A_Low", (0, 0, 0.35), -20, 28, lens=50, dist=2.4)
        shot("w_" + gset[0], cam, False, True, "VERTEX")
        if gset[0] == "DEF-paw.L":     # close-up of the arm root band (linear skin-to-paw blend)
            shot("w_paw_close", vr.camera("A_Paw", (0.44, 0, 0.40), 0, 0, ortho=0.42), False, True, "VERTEX")
        for o in others:
            if o.name.startswith("CH_Vie_PawPads"):
                o.hide_render = True

    # sheet
    P, G, M_, LBL = 440, 20, 24, 34
    cols, rows = 4, 4
    W = M_ * 2 + cols * P + (cols - 1) * G
    HEAD, FOOT = 78, 110
    H = HEAD + rows * (LBL + P) + (rows - 1) * G + FOOT + M_
    canvas = new_canvas(W, H)
    panels = [("arm_front", "Armatür, ön (kemikler önde çizili)"), ("arm_side", "Armatür, yan"),
              ("regions_front", "Kontrol bölgeleri, ön"), ("regions_tq", "Kontrol bölgeleri, 3/4"),
              ("w_DEF-body_upper", "Ağırlık: DEF-body_upper"), ("w_DEF-body_mid", "Ağırlık: DEF-body_mid"),
              ("w_DEF-body", "Ağırlık: DEF-body (taban)"),
              ("w_DEF-lobe_front.L", "Ağırlık: lob ön.L + arka.L (alttan)"),
              ("w_DEF-shoulder.L", "Ağırlık: omuz.L + yarım yörünge (x0,5)"), ("w_DEF-arm.L", "Ağırlık: DEF-arm.L (esneyen kol)"),
              ("w_DEF-paw.L", "Ağırlık: DEF-paw.L (sert pati)"), ("w_paw_close", "Pati.L yakın: kol kökü geçiş bandı"),
              ("legend", "Renkler")]
    texts = {k: (t, 20) for k, t in panels}
    texts["title"] = ("CH_Vie  ·  KL-014B rig genel görünümü", 34)
    st = {}
    sp = os.path.join(out, "rig_stats.json")
    if not os.path.exists(sp):
        sp = os.path.join(os.path.dirname(os.path.abspath(out)), "rig_stats.json")
    if os.path.exists(sp):
        with open(sp, encoding="utf-8") as f:
            st = json.load(f)
    texts["foot1"] = ("Kemik: %d (deform %d)  ·  shape key: göz 8+8, ağız 9  ·  en fazla 4 etki/köşe, normalize  ·  üçgen %s"
                      % (len(st.get("bones", [])), len(st.get("deform_bones", [])),
                         "{:,}".format(st.get("tris", 0)).replace(",", ".")), 19)
    texts["foot2"] = ("Kısıt: Copy Rotation x2 (omuz yarım yörünge) + Child Of x2 (kol omzu izler) + Stretch To x2 "
                      "(kol esnemesi); dışa aktarımda pişirilir  ·  Workbench, ağırlık mavi 0 → kırmızı 1", 19)
    legend = [("root (deform değil)", "root"), ("body (taban)", "DEF-body"), ("body_mid", "DEF-body_mid"),
              ("body_upper", "DEF-body_upper"), ("lob ön.L / ön.R", "DEF-lobe_front.L"),
              ("lob arka.L / arka.R", "DEF-lobe_back.L"), ("omuz (yörünge)", "DEF-shoulder.L"),
              ("omuz yumuşak (x0,5)", "DEF-shoulder_soft.L"),
              ("kol (esneyen)", "DEF-arm.L"), ("pati (sert) + pedler", "DEF-paw.L")]
    for i, (t, _) in enumerate(legend):
        texts["lg%d" % i] = (t, 19)
    labels = vr.make_labels(texts, out, W - 2 * M_, 44)
    vr.over(canvas, labels["title"], M_, 16)
    for i, (key, _) in enumerate(panels):
        r, c = divmod(i, cols)
        x = M_ + c * (P + G)
        y = HEAD + r * (LBL + P + G)
        vr.over(canvas, labels[key][5:5 + LBL, :P], x, y - 4)
        py = y + LBL
        vr.fill(canvas, x, py, P, P, PANEL_BG)
        if key.startswith("arm_"):
            v = key[4:]
            vr.over(canvas, vr.downsample2(vr.load(renders["body_" + v])), x, py)
            bones = vr.downsample2(vr.load(renders["bones_" + v]))
            vr.over(canvas, bones, x, py)
        elif key == "legend":
            for j, (t, bn) in enumerate(legend):
                yy = py + 14 + j * 40
                vr.fill(canvas, x + 14, yy + 6, 26, 22, BONE_COLORS[bn])
                vr.over(canvas, labels["lg%d" % j][5:5 + LBL, :P - 54], x + 50, yy)
        else:
            vr.over(canvas, vr.downsample2(vr.load(renders[key])), x, py)
    fy = HEAD + rows * (LBL + P) + (rows - 1) * G + 10
    vr.over(canvas, labels["foot1"][4:40], M_, fy)
    vr.over(canvas, labels["foot2"][4:40], M_, fy + 32)
    path = os.path.join(out, "rig_overview.png")
    vr.save(canvas, path)
    log("sheet", path)
    for p in renders.values():
        os.remove(p)
    # restore
    for o in tmp.objects:
        bpy.data.objects.remove(o)
    bpy.data.collections.remove(tmp)
    for o in meshes():
        o.hide_render = False


EXP_ORDER = ["Happy", "Excited", "Curious", "Thinking", "Surprised", "Tired", "Sleeping", "Giggling", "Speaking"]
EXP_TR = {"Happy": "Mutlu", "Excited": "Heyecanlı", "Curious": "Meraklı", "Thinking": "Düşünceli",
          "Surprised": "Şaşkın", "Tired": "Yorgun", "Sleeping": "Uyuyor", "Giggling": "Kıkırdıyor",
          "Speaking": "Konuşuyor"}


def sheet_grid(out, arm, sc, items, cam_main, cam_face, title, fname, foot, extra=None):
    """items: [(action, label)]. Each cell: full view P x P and a face close-up P/2 x P/2 beside it."""
    P, G, M_, LBL = 560, 22, 24, 34
    F = P // 2
    cols = 3
    rows = (len(items) + cols - 1) // cols
    CW = P + 10 + F
    W = M_ * 2 + cols * CW + (cols - 1) * G
    HEAD, FOOT = 78, 60
    H = HEAD + rows * (LBL + P) + (rows - 1) * G + FOOT + M_
    canvas = new_canvas(W, H)
    texts = {"title": (title, 34), "foot": (foot, 19)}
    for i, (_, t) in enumerate(items):
        texts["c%d" % i] = (t, 22)
    labels = vr.make_labels(texts, out, W - 2 * M_, 44)
    vr.over(canvas, labels["title"], M_, 16)
    for i, (act, _) in enumerate(items):
        use_action(arm, act)
        tmp = extra(act) if extra else None
        pm = os.path.join(out, "_cell.png")
        pf = os.path.join(out, "_face.png")
        vr.render(cam_main, pm, P * 2)
        vr.render(cam_face, pf, F * 2)
        if tmp:
            for o in tmp:
                bpy.data.objects.remove(o)
        r, c = divmod(i, cols)
        x = M_ + c * (CW + G)
        y = HEAD + r * (LBL + P + G)
        vr.over(canvas, labels["c%d" % i][5:5 + LBL, :CW], x, y - 4)
        py = y + LBL
        panel(canvas, pm, x, py, P)
        panel(canvas, pf, x + P + 10, py, F)
        os.remove(pm)
        os.remove(pf)
    fy = HEAD + rows * (LBL + P) + (rows - 1) * G + 10
    vr.over(canvas, labels["foot"][4:40], M_, fy)
    path = os.path.join(out, fname)
    vr.save(canvas, path)
    log("sheet", path)


def eevee(sc, samples=48):
    vr.set_engine(sc, "eevee")
    sc.eevee.taa_render_samples = samples
    vr.use_look(sc, "neutral")


def sheet_B(out, arm, sc):
    eevee(sc)
    cam = vr.camera("B_Main", (0, 0, 0.50), -16, 6, lens=55, dist=2.45)
    face = vr.camera("B_Face", (0.0, 0, 0.575), -16, 4, lens=85, dist=1.55)
    items = [("EXP_" + k, "%s · %s" % (EXP_TR[k], k)) for k in EXP_ORDER]
    sheet_grid(out, arm, sc, items, cam, face, "CH_Vie  ·  KL-014B ifade sayfası (9 ifade, aynı kamera, ışık, ölçek)",
               "expression_sheet.png", "Her ifade tek rig'in kombinasyonu: göz + ağız shape key'leri (root özellikleri), "
               "gövde, lob, omuz ve pati kemikleri  ·  EEVEE, nötr ışık  ·  sağda yüz yakın plan")


POSE_ORDER = [("WaveOne", "Tek pati selam"), ("WaveTwo", "İki pati selam"), ("Thinking", "Düşünme (pati çenede)"),
              ("Heart", "Kalp (iki pati)"), ("EyeRub", "Göz ovma"), ("Sleeping", "Uyku (gevşek kollar)"),
              ("Yawn", "Esneme"), ("WindowHold", "Pencere kenarını tutma"), ("WindowPull", "Pencere kenarını çekme")]


def sheet_C(out, arm, sc):
    eevee(sc)
    cam = vr.camera("C_Main", (0, 0, 0.48), -24, 8, lens=50, dist=2.55)
    face = vr.camera("C_Face", (0.0, 0, 0.56), -24, 6, lens=70, dist=1.65)
    tmpc = bpy.data.collections.new("TMP_props")
    sc.collection.children.link(tmpc)

    def extra(act):
        ob = window_panel(tmpc, arm)
        return [ob] if ob else None

    items = [("POSE_" + k, t) for k, t in POSE_ORDER]
    sheet_grid(out, arm, sc, items, cam, face, "CH_Vie  ·  KL-014B poz sayfası",
               "pose_sheet.png", "Pencere pozlarındaki düz panel geçici basit geometridir (gerçek popup değil); "
               "yeri aksiyon verisinden gelir, patiler üst kenarına temas çözücüyle oturur  ·  pati ve pedler DEF-paw ile sert hareket eder", extra=extra)
    bpy.data.collections.remove(tmpc)


DEFORM_ORDER = [("Neutral", "Nötr"), ("Squash", "Ezilme (yumuşak)"), ("Stretch", "Uzama (dikey)"),
                ("SideLean", "Yana eğilme"), ("LeanForward", "Öne eğilme"), ("ArmExtend", "Kol uzatma"),
                ("ArmRaise", "Kol kaldırma"), ("Reach", "Uzanırken esneme"), ("Collapse", "Bitkin çökmüş")]


def surface_metrics(arm, rest):
    """Body volume, inverted triangles, and how far decals and pads sit from the skin (signed, metres)."""
    dg = bpy.context.evaluated_depsgraph_get()
    body = bpy.data.objects["CH_Vie_Body"]
    co, tri = evaluated_coords(body, dg)
    vol, n = tri_geom(co, tri)
    out = {"volume": vol}
    if rest is not None:
        a1, a0 = np.linalg.norm(n, axis=1), np.linalg.norm(rest["normals"], axis=1)
        ratio = a1 / np.maximum(a0, 1e-12)
        folded, old, _ = folds(rest["co"], co, tri, rest["nbr"])
        out.update(volume_ratio=vol / rest["volume"], folded=folded, flipped_vs_rest=old,
                   tri_area_min=float(ratio.min()), tri_area_max=float(ratio.max()))
        out["paw_clearance"] = paw_clearance(body, co, tri, paw_points(body, co, dg))
        w = window_metrics(arm)
        if w:
            out["window"] = w
    else:
        if "nbr" not in _CACHE:
            _CACHE["nbr"] = neighbourhoods(len(co), tri)
        out.update(normals=n, co=co, nbr=_CACHE["nbr"])
    bvh = BVHTree.FromPolygons([Vector(p) for p in co], [tuple(t) for t in tri])
    gaps = {}
    for ob in meshes():
        if ob == body:
            continue
        P, _ = evaluated_coords(ob, dg)
        d = []
        for p in P[:: max(1, len(P) // 120)]:
            loc, nrm, _, dist = bvh.find_nearest(Vector(p))
            s = 1.0 if (Vector(p) - loc).dot(nrm) >= 0 else -1.0
            d.append(s * dist)
        gaps[ob.name] = (float(min(d)), float(max(d)))
    out["decal_gap"] = gaps
    return out


def sheet_D(out, arm, sc):
    eevee(sc, 32)
    R = 880
    front = vr.camera("D_Front", (0, 0, 0.55), 0, 0, ortho=1.55)
    side = vr.camera("D_Side", (0, 0, 0.55), 90, 0, ortho=1.55)
    use_action(arm, "DEFORM_Neutral")
    rest = surface_metrics(arm, None)
    metrics = {}
    shots = {}
    for k, _ in DEFORM_ORDER:
        use_action(arm, "DEFORM_" + k)
        m = surface_metrics(arm, rest)
        metrics[k] = m
        for v, cam in (("front", front), ("side", side)):
            p = os.path.join(out, "_D_%s_%s.png" % (k, v))
            vr.render(cam, p, R)
            shots[(k, v)] = p
    rest_out = {v: outline(vr.downsample2(vr.load(shots[("Neutral", v)]))[..., 3]) for v in ("front", "side")}

    P, G, M_, LBL = 440, 22, 24, 34
    cols = 3
    CW = 2 * P + 8
    rows = 3
    W = M_ * 2 + cols * CW + (cols - 1) * G
    HEAD, FOOT = 78, 92
    H = HEAD + rows * (LBL + P + 30) + (rows - 1) * G + FOOT + M_
    canvas = new_canvas(W, H)
    texts = {"title": ("CH_Vie  ·  KL-014B deformasyon sayfası (ön + yan, ince çizgi = nötr silüet)", 34)}
    for i, (k, t) in enumerate(DEFORM_ORDER):
        m = metrics[k]
        texts["c%d" % i] = (t, 22)
        texts["m%d" % i] = ("hacim %.1f%%  ·  katlanan üçgen %d  ·  üçgen alanı x%.2f..x%.2f"
                            % (100 * m["volume_ratio"], m["folded"], m["tri_area_min"], m["tri_area_max"]), 18)
    texts["foot1"] = ("Hacim: kapalı gövde ağının hacmi, nötre oranla. Ezilme/uzama ölçeği hacmi korur (x·y·z = 1). "
                      "Fizik ve soft-body yok; ayrıntı deform_metrics.json", 19)
    texts["foot2"] = ("Katlanan üçgen: yerel dönüşü (3 halka, Kabsch) çıkarıldıktan sonra hâlâ ters bakan yüzey; sert dönen pati "
                      "sayılmaz  ·  göz, ağız ve pedlerin deriye uzaklığı deform_metrics.json", 19)
    labels = vr.make_labels(texts, out, W - 2 * M_, 44)
    vr.over(canvas, labels["title"], M_, 16)
    for i, (k, _) in enumerate(DEFORM_ORDER):
        r, c = divmod(i, cols)
        x = M_ + c * (CW + G)
        y = HEAD + r * (LBL + P + 30 + G)
        vr.over(canvas, labels["c%d" % i][5:5 + LBL, :CW], x, y - 4)
        py = y + LBL
        for j, v in enumerate(("front", "side")):
            px = x + j * (P + 8)
            panel(canvas, shots[(k, v)], px, py, P)
            if k != "Neutral":
                draw_mask(canvas, rest_out[v], px, py, "6E5A8C", 0.75)
        vr.over(canvas, labels["m%d" % i][8:8 + 28, :CW], x, py + P + 2)
    fy = HEAD + rows * (LBL + P + 30) + (rows - 1) * G + 10
    vr.over(canvas, labels["foot1"][4:40], M_, fy)
    vr.over(canvas, labels["foot2"][4:40], M_, fy + 32)
    path = os.path.join(out, "deformation_sheet.png")
    vr.save(canvas, path)
    log("sheet", path)
    for p in shots.values():
        os.remove(p)
    mfile = os.path.join(out, "deform_metrics.json")
    data = {}
    if os.path.exists(mfile):
        with open(mfile, encoding="utf-8") as f:
            data = json.load(f)
    data["deform"] = {k: {kk: vv for kk, vv in m.items() if kk not in ARRAYS} for k, m in metrics.items()}
    data["deform"]["Neutral"] = {"volume": rest["volume"], "decal_gap": rest["decal_gap"]}
    with open(mfile, "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2)


ARRAYS = ("normals", "co", "nbr")


def motion_summary(frames):
    """Worst value of every check over the sampled frames of a motion, with the frame it happened on."""
    fs = sorted(frames)
    pick = lambda key, worst: worst(fs, key=key)
    s = dict(frames[pick(lambda f: frames[f]["tri_area_min"], min)])
    f = pick(lambda f: frames[f]["folded"], max)
    s.update(folded=frames[f]["folded"], folded_frame=f, flipped_vs_rest=max(frames[g]["flipped_vs_rest"] for g in fs),
             volume_ratio_range=[min(frames[g]["volume_ratio"] for g in fs), max(frames[g]["volume_ratio"] for g in fs)])
    s["paw_clearance"] = {k: min((frames[g]["paw_clearance"][k] for g in fs
                                  if frames[g]["paw_clearance"][k] is not None), default=None) for k in "LR"}
    w = [g for g in fs if "window" in frames[g]]
    if w:
        s["window"] = {"paw_gap_range": {k: [min(frames[g]["window"]["paw_gap"][k] for g in w),
                                             max(frames[g]["window"]["paw_gap"][k] for g in w)] for k in "LR"},
                       "paw_gap": {k: max(frames[g]["window"]["paw_gap"][k] for g in w) for k in "LR"},
                       "torso_clearance": min(frames[g]["window"]["torso_clearance"] for g in w),
                       "deepest_inside": min(frames[g]["window"]["deepest_inside"] for g in w)}
    s["frames"] = {str(g): {k: frames[g][k] for k in ("folded", "volume_ratio", "paw_clearance", "window")
                            if k in frames[g]} for g in fs}
    return s


def all_action_metrics(out, arm):
    """Volume and decal checks for every expression and pose action as well (deform_metrics.json)."""
    use_action(arm, "REST")
    rest = surface_metrics(arm, None)
    res = {}
    for act in sorted(a.name for a in bpy.data.actions if a.name.split("_")[0] in ("EXP", "POSE", "DEFORM")):
        use_action(arm, act)
        m = surface_metrics(arm, rest)
        res[act] = {k: v for k, v in m.items() if k not in ARRAYS}
    for act in sorted(a.name for a in bpy.data.actions if a.name.startswith("MOTION_")):
        a_ = bpy.data.actions[act]
        frames = {}
        for f in range(int(a_.frame_start), int(a_.frame_end) + 1, 2):
            use_action(arm, act, f)
            frames[f] = {k: v for k, v in surface_metrics(arm, rest).items() if k not in ARRAYS}
        res[act] = motion_summary(frames)
    mfile = os.path.join(out, "deform_metrics.json")
    data = {}
    if os.path.exists(mfile):
        with open(mfile, encoding="utf-8") as f:
            data = json.load(f)
    data["all_actions"] = res
    with open(mfile, "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2)
    for k, m in res.items():
        gaps = m["decal_gap"]
        lo = min(v[0] for v in gaps.values())
        hi = max(v[1] for v in gaps.values())
        extra = ""
        if "window" in m:
            w = m["window"]
            extra = " | panel gap L %.4f R %.4f torso %.4f deepest %.4f" % (
                w["paw_gap"]["L"], w["paw_gap"]["R"], w["torso_clearance"], w["deepest_inside"])
        pc = " ".join("%s %s" % (s, "-" if v is None else "%.3f" % v) for s, v in m["paw_clearance"].items())
        log("%-22s vol %.3f folded %d (vs rest %d) area %.2f..%.2f decal %.4f..%.4f paw-torso %s%s"
            % (k, m["volume_ratio"], m["folded"], m["flipped_vs_rest"], m["tri_area_min"], m["tri_area_max"], lo, hi,
               pc, extra))


def sheet_contact(out, arm, sc):
    eevee(sc, 16)
    cam = vr.camera("K_Main", (0, 0, 0.50), -22, 7, lens=50, dist=2.55)
    acts = [a.name for a in bpy.data.actions if a.name.split("_")[0] in ("EXP", "POSE", "DEFORM")]
    P, cols = 360, 7
    rows = (len(acts) + cols - 1) // cols
    texts = {"c%d" % i: (a, 18) for i, a in enumerate(acts)}
    labels = vr.make_labels(texts, out, P, 30)
    canvas = new_canvas(cols * P, rows * (P + 30))
    for i, a in enumerate(acts):
        use_action(arm, a)
        p = os.path.join(out, "_k.png")
        vr.render(cam, p, P)
        r, c = divmod(i, cols)
        panel(canvas, p, c * P, r * (P + 30) + 30, P, ss=False)
        vr.over(canvas, labels["c%d" % i][:30], c * P, r * (P + 30))
        os.remove(p)
    vr.save(canvas, os.path.join(out, "contact.png"))
    log("sheet contact")


MOTION_SEGMENTS = [("MOTION_EyeRub", "Göz ovma (iki pati gözlerde)"), ("MOTION_Heart", "İki pati kalp"),
                   ("MOTION_Wave", "Tek pati selam"), ("MOTION_Yawn", "Esneme (kollar yukarı, gerinerek)"),
                   ("MOTION_WindowPull", "Pencere: kenarı tutma ve içeri çekme (rig denemesi, A02 değil)"),
                   ("MOTION_SquashStretch", "Ezilme ve uzama (zıplama hazırlığı)")]


def sheet_E(out, arm, sc, res=540):
    eevee(sc, 16)
    body_cam = vr.camera("E_Main", (0, 0, 0.52), -16, 6, lens=50, dist=2.7)
    face_cam = vr.camera("E_Face", (0.0, 0, 0.575), -16, 4, lens=85, dist=1.55)
    frames_dir = os.path.join(out, "_frames")
    os.makedirs(frames_dir, exist_ok=True)
    TOP = 56
    W, H = res * 2, res + TOP
    texts = {"s%d" % i: (t, 24) for i, (_, t) in enumerate(MOTION_SEGMENTS)}
    labels = vr.make_labels(texts, out, W, 44)
    tmpc = bpy.data.collections.new("TMP_props")
    sc.collection.children.link(tmpc)
    n = 0
    for i, (act, _) in enumerate(MOTION_SEGMENTS):
        a_ = bpy.data.actions[act]
        for f in range(int(a_.frame_start), int(a_.frame_end) + 1):
            use_action(arm, act, f)
            for o in list(tmpc.objects):
                bpy.data.objects.remove(o)
            window_panel(tmpc, arm)
            pb, pf = os.path.join(out, "_eb.png"), os.path.join(out, "_ef.png")
            vr.render(body_cam, pb, res)
            vr.render(face_cam, pf, res)
            canvas = new_canvas(W, H)
            vr.fill(canvas, 0, TOP, res, res, PANEL_BG)
            vr.fill(canvas, res, TOP, res, res, "F1EEF4")
            vr.over(canvas, vr.load(pb), 0, TOP)
            vr.over(canvas, vr.load(pf), res, TOP)
            vr.over(canvas, labels["s%d" % i][4:4 + 44, :W - 14], 14, 6)
            n += 1
            vr.save(canvas, os.path.join(frames_dir, "f%05d.png" % n))
    for p in (pb, pf):
        os.remove(p)
    for o in list(tmpc.objects):
        bpy.data.objects.remove(o)
    bpy.data.collections.remove(tmpc)
    encode_mp4(frames_dir, n, W, H, os.path.join(out, "rig_motion.mp4"))
    shutil.rmtree(frames_dir)


def encode_mp4(frames_dir, n, W, H, path):
    sc = bpy.data.scenes.new("ENCODE")
    sc.render.resolution_x, sc.render.resolution_y = W, H
    sc.render.resolution_percentage = 100
    sc.render.fps = 30
    sc.frame_start, sc.frame_end = 1, n
    se = sc.sequence_editor_create()
    strips = se.strips if hasattr(se, "strips") else se.sequences
    files = sorted(os.listdir(frames_dir))
    st = strips.new_image("frames", os.path.join(frames_dir, files[0]), 1, 1)
    for fn in files[1:]:
        st.elements.append(fn)
    st.frame_final_duration = n
    imf = sc.render.image_settings
    if hasattr(imf, "media_type"):
        imf.media_type = "VIDEO"
    imf.file_format = "FFMPEG"
    sc.render.ffmpeg.format = "MPEG4"
    sc.render.ffmpeg.codec = "H264"
    sc.render.ffmpeg.constant_rate_factor = "HIGH"
    sc.render.ffmpeg.gopsize = 30
    sc.view_settings.view_transform = "Standard"
    sc.render.use_sequencer = True
    sc.render.filepath = path
    bpy.ops.render.render(animation=True, scene=sc.name)
    produced = [f for f in os.listdir(os.path.dirname(path)) if f.startswith(os.path.basename(path)[:-4])]
    log("mp4", path, produced)
    # Blender appends the frame range to the name: rename to the requested file
    for f in produced:
        if f.endswith(".mp4") and f != os.path.basename(path):
            full = os.path.join(os.path.dirname(path), f)
            if os.path.exists(path):
                os.remove(path)
            os.replace(full, path)
    bpy.data.scenes.remove(sc)


def main(a):
    blend = os.path.abspath(a.blend)
    bpy.ops.wm.open_mainfile(filepath=blend, load_ui=False)
    sc = vr.setup_scene("eevee")
    out = os.path.abspath(a.out)
    os.makedirs(out, exist_ok=True)
    arm = bpy.data.objects["CH_Vie_Rig"]
    sheets = a.sheets.split(",")
    if "contact" in sheets:
        sheet_contact(out, arm, sc)
    if "D" in sheets:
        sheet_D(out, arm, sc)
    if "M" in sheets:
        all_action_metrics(out, arm)
    if "B" in sheets:
        sheet_B(out, arm, sc)
    if "C" in sheets:
        sheet_C(out, arm, sc)
    if "E" in sheets:
        sheet_E(out, arm, sc, a.video_res)
    if "A" in sheets:
        sheet_A(out, arm, sc)


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser()
    p.add_argument("--blend", default=os.path.join(ASSET_DIR, "CH_Vie_rig.blend"))
    p.add_argument("--out", required=True)
    p.add_argument("--sheets", default="A,B,C,D,M,E")
    p.add_argument("--video-res", type=int, default=540)
    main(p.parse_args(argv))
