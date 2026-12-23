"""
CH_Vie review renders and one review sheet (KL-014A). Reads the master, never saves it.

  blender --background --factory-startup --offline-mode \
      --python assets/vie/build/vie_render.py -- --out design/vie-3d/review [--stats stats.json] [--only views]

Renders (real Blender renders, film transparent, Standard view transform):
  neutral light: front, side, back (orthographic), threequarter (50 mm, az 40, el 12), face, paw,
  prev120, prev80
  concept light: c_front, c_side, c_back, c_threequarter, and beauty: the hero camera with a
  temporary arm pose that is undone after the render (no rig, nothing saved)
  wire_front, wire_threequarter (Workbench, delivered Subdivision 1 mesh)
Sheet: review_sheet.png, or with --prev the concept comparison sheet review_sheet_<cur>.png, composed with numpy
(no Pillow); labels are Workbench text renders. The dark background and the halo of the concept-light
row are added in the sheet (post effect), not rendered.
Also prints sRGB samples of lit / mid / shadow body areas for the palette check.
"""
import argparse
import json
import math
import os
import sys

import bpy
import numpy as np
from bpy_extras.object_utils import world_to_camera_view
from mathutils import Matrix, Quaternion, Vector

WARM_DARK = "2D2629"
SHEET_BG = "EEEAF1"
INK = "2D2629"
BODY_HEXES = {"highlight": "EDE5FB", "body": "D7C6F6", "shadow": "B39AD9"}


def lin(h):
    c = [int(h[i:i + 2], 16) / 255.0 for i in (0, 2, 4)]
    return tuple(x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in c)


def rgb8(h):
    return np.array([int(h[i:i + 2], 16) / 255.0 for i in (0, 2, 4)], np.float32)


def log(*a):
    print("[vie_render]", *a)
    sys.stdout.flush()


# ---------------------------------------------------------------- scene setup

def setup_scene(engine):
    sc = bpy.context.scene
    sc.view_settings.view_transform = "Standard"
    sc.view_settings.look = "None"
    sc.view_settings.exposure = 0.0
    sc.view_settings.gamma = 1.0
    sc.render.film_transparent = True
    sc.render.image_settings.file_format = "PNG"
    sc.render.image_settings.color_mode = "RGBA"
    sc.render.resolution_percentage = 100

    world = bpy.data.worlds.new("W_Review")
    sc.world = world
    if bpy.app.version < (5, 0, 0):
        world.use_nodes = True
    bg = next(n for n in world.node_tree.nodes if n.type == "BACKGROUND")
    bg.inputs["Color"].default_value = lin("F1EDF7") + (1.0,)
    bg.inputs["Strength"].default_value = AMBIENT

    # neutral: V2 key sun angle 20 -> 35 degrees, a broader and softer highlight (owner: less plastic)
    # concept: the concept board's look, a soft key and lavender-pink rims for a dark background
    rigs = {
        "neutral": (("Key", -35, 45, KEY, 35, (1.0, 0.965, 0.92)), ("Fill", 60, 15, FILL, 40, None),
                    ("Rim", 170, 30, RIM, 20, None)),
        "concept": (("CKey", -40, 40, 2.3, 45, (1.0, 0.96, 0.93)), ("CFill", 55, 10, 0.55, 50, (0.86, 0.82, 1.0)),
                    ("CRimL", -150, 22, 1.5, 25, (1.0, 0.80, 0.94)), ("CRimR", 150, 22, 1.5, 25, (0.90, 0.80, 1.0)),
                    ("CBounce", 0, -50, 0.30, 60, (1.0, 0.86, 0.93))),
    }
    LIGHTS.clear()
    for look, rig in rigs.items():
        for name, az, el, strength, angle, color in rig:
            ld = bpy.data.lights.new("L_" + name, "SUN")
            ld.energy = strength
            ld.angle = math.radians(angle)
            if color:
                ld.color = color   # a slightly warm key keeps lit lavender from clipping blue
            ob = bpy.data.objects.new("L_" + name, ld)
            sc.collection.objects.link(ob)
            d = direction(az, el)
            ob.rotation_euler = (-d).to_track_quat("-Z", "Y").to_euler()
            LIGHTS.append((look, ob))
    use_look(sc, "neutral")

    set_engine(sc, engine)
    return sc


LIGHTS = []
LOOKS = {"neutral": ("F1EDF7", None), "concept": ("C9B6E6", 0.42)}   # world colour, strength (None = AMBIENT)


def use_look(sc, look):
    for lk, ob in LIGHTS:
        ob.hide_render = lk != look
    colour, strength = LOOKS[look]
    bg = next(n for n in sc.world.node_tree.nodes if n.type == "BACKGROUND")
    bg.inputs["Color"].default_value = lin(colour) + (1.0,)
    bg.inputs["Strength"].default_value = AMBIENT if strength is None else strength


# ---------------------------------------------------------------- temporary pose (beauty render only)

def pose_arms(body, targets, show_pads_to=None):
    """Swing the arms towards target directions for one render: arm cage vertices are rotated about a
    pivot just inside each arm root, fading out at the root; the paw pads follow rigidly. With
    show_pads_to (a direction towards the viewer), each arm is also twisted about its new axis so the
    pads face that way. Not a rig: nothing is stored, and the returned function restores the original
    coordinates."""
    if body.matrix_world != Matrix.Identity(4):
        raise RuntimeError("pose_arms expects CH_Vie_Body at the world origin with no rotation or scale")
    me = body.data
    orig = [v.co.copy() for v in me.vertices]
    pad_mats = {}
    for side, target in targets.items():
        root = Vector(body["vie_arm_root_" + side])
        n = Vector(body["vie_arm_normal_" + side]).normalized()
        d0 = Vector(body["vie_arm_dir_" + side]).normalized()
        t = Vector(target).normalized()
        axis = d0.cross(t)
        if axis.length < 1e-6:
            continue
        axis.normalize()
        ang = d0.angle(t)
        pivot = root - n * 0.03
        swing = Quaternion(axis, ang)
        pads = bpy.data.objects.get("CH_Vie_PawPads." + side)
        twist = 0.0
        if pads and show_pads_to is not None:
            # signed angle about t from the swung pad normal to the viewer, both flattened across t
            pn = swing @ (pads.matrix_world.translation - Vector(body["vie_paw_" + side])).normalized()
            a_ = (pn - t * pn.dot(t)).normalized()
            b_ = (Vector(show_pads_to) - t * Vector(show_pads_to).dot(t)).normalized()
            twist = math.atan2(a_.cross(b_).dot(t), a_.dot(b_))
        for v in me.vertices:
            rel = v.co - root
            h = rel.dot(n)
            if h <= 0.0 or rel.length > 0.30:
                continue
            w = h / 0.05
            w = 1.0 if w >= 1.0 else w * w * (3 - 2 * w)
            v.co = pivot + (Quaternion(t, twist * w) @ Quaternion(axis, ang * w)) @ (v.co - pivot)
        if pads:
            pad_mats[pads.name] = pads.matrix_world.copy()
            rq = (Quaternion(t, twist) @ swing).to_matrix().to_4x4()
            rot = Matrix.Translation(pivot) @ rq @ Matrix.Translation(-pivot)
            pads.matrix_world = rot @ pads.matrix_world
    me.update()

    def restore():
        for v, co in zip(me.vertices, orig):
            v.co = co
        me.update()
        for name, m in pad_mats.items():
            bpy.data.objects[name].matrix_world = m
    return restore


def set_engine(sc, engine):
    if engine == "eevee":
        sc.render.engine = "BLENDER_EEVEE"
        sc.eevee.taa_render_samples = 64
    else:
        sc.render.engine = "CYCLES"
        sc.cycles.device = "CPU"
        sc.cycles.samples = 64
        sc.cycles.use_denoising = True


def direction(az, el):
    """Unit vector from the subject towards the viewer. az 0 = front (-Y), 90 = Vie's left (+X)."""
    a, e = math.radians(az), math.radians(el)
    return Vector((math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e)))


def camera(name, target, az, el, ortho=None, lens=50, dist=3.0, roll=0.0):
    cd = bpy.data.cameras.new(name)
    if ortho:
        cd.type = "ORTHO"
        cd.ortho_scale = ortho
    else:
        cd.lens = lens
    cd.sensor_width = 36
    cd.clip_end = 50
    ob = bpy.data.objects.new(name, cd)
    bpy.context.scene.collection.objects.link(ob)
    ob.location = Vector(target) + direction(az, el) * dist
    q = (Vector(target) - ob.location).to_track_quat("-Z", "Y")
    ob.rotation_euler = (q @ Quaternion((0, 0, 1), math.radians(roll))).to_euler()
    return ob


def render(cam, path, res):
    sc = bpy.context.scene
    sc.camera = cam
    sc.render.resolution_x = res
    sc.render.resolution_y = res
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)
    log("rendered", os.path.basename(path))


# ---------------------------------------------------------------- image io

def load(path):
    img = bpy.data.images.load(path, check_existing=False)
    w, h = img.size
    a = np.empty(w * h * 4, np.float32)
    img.pixels.foreach_get(a)
    bpy.data.images.remove(img)
    return a.reshape(h, w, 4)[::-1].copy()   # row 0 = top


def save(arr, path):
    h, w = arr.shape[:2]
    img = bpy.data.images.new("sheet_out", w, h, alpha=True)
    out = np.ones((h, w, 4), np.float32)
    out[..., :arr.shape[2]] = arr
    img.pixels.foreach_set(out[::-1].ravel())
    img.filepath_raw = path
    img.file_format = "PNG"
    img.save()
    bpy.data.images.remove(img)


def downsample2(a):
    pm = a.copy()
    pm[..., :3] *= pm[..., 3:4]
    h, w = pm.shape[0] // 2, pm.shape[1] // 2
    pm = pm[:h * 2, :w * 2].reshape(h, 2, w, 2, 4).mean(axis=(1, 3))
    alpha = pm[..., 3:4]
    pm[..., :3] = np.where(alpha > 1e-6, pm[..., :3] / np.maximum(alpha, 1e-6), 0)
    return pm


def over(canvas, img, x, y):
    h, w = img.shape[:2]
    a = img[..., 3:4]
    region = canvas[y:y + h, x:x + w]
    region[...] = img[..., :3] * a + region * (1 - a)


def fill(canvas, x, y, w, h, hexs):
    canvas[y:y + h, x:x + w] = rgb8(hexs)


# ---------------------------------------------------------------- labels

def make_labels(texts, out_dir, width_px, height_px=34):
    """Render each label with Workbench in its own scene. Returns {key: rgba array}."""
    main = bpy.context.window.scene if bpy.context.window else bpy.context.scene
    sc = bpy.data.scenes.new("LABELS")
    sc.render.engine = "BLENDER_WORKBENCH"
    sc.display.shading.light = "FLAT"
    sc.display.shading.color_type = "SINGLE"
    sc.display.shading.single_color = lin(INK)
    sc.display.render_aa = "16"
    sc.view_settings.view_transform = "Standard"
    sc.render.film_transparent = True
    sc.render.image_settings.color_mode = "RGBA"
    sc.render.resolution_x = width_px
    sc.render.resolution_y = height_px
    sc.render.resolution_percentage = 100
    units_per_px = 0.02
    cd = bpy.data.cameras.new("C_Label")
    cd.type = "ORTHO"
    cd.ortho_scale = width_px * units_per_px
    cam = bpy.data.objects.new("C_Label", cd)
    sc.collection.objects.link(cam)
    cam.location = (0, 0, 10)
    sc.camera = cam
    td = bpy.data.curves.new("T_Label", "FONT")
    td.align_x = "LEFT"
    td.align_y = "CENTER"
    tob = bpy.data.objects.new("T_Label", td)
    sc.collection.objects.link(tob)
    tob.location = (-width_px * units_per_px / 2 + 0.05, 0, 0)
    out = {}
    for key, (text, size_px) in texts.items():
        td.body = text
        td.size = size_px * units_per_px
        path = os.path.join(out_dir, "_label_%s.png" % key)
        sc.render.filepath = path
        bpy.ops.render.render(write_still=True, scene=sc.name)
        out[key] = load(path)
        os.remove(path)
    bpy.data.scenes.remove(sc)
    return out


# ---------------------------------------------------------------- palette sampling

def sample_body(cam, img_path, points):
    """points: {name: world xz on the front}. Rays from the camera find the body surface; returns sRGB hex."""
    sc = bpy.context.scene
    dg = bpy.context.evaluated_depsgraph_get()
    img = load(img_path)
    h, w = img.shape[:2]
    out = {}
    for name, (x, z) in points.items():
        hit, loc, *_ = sc.ray_cast(dg, Vector((x, -5, z)), Vector((0, 1, 0)))
        if not hit:
            continue
        uv = world_to_camera_view(sc, cam, loc)
        px, py = int(uv.x * w), int((1 - uv.y) * h)
        patch = img[py - 3:py + 4, px - 3:px + 4, :3].reshape(-1, 3).mean(axis=0)
        out[name] = "#%02X%02X%02X" % tuple(int(round(c * 255)) for c in patch)
    return out


# ---------------------------------------------------------------- main

AMBIENT, KEY, FILL, RIM = 0.66, 1.9, 0.45, 1.0
# temporary beauty pose (hero): Vie's left paw waves up beside the face, the right paw is held low in front
BEAUTY_POSE = {"L": (0.62, -0.42, 0.66), "R": (-0.80, -0.30, -0.52)}
BEAUTY_ROLL = -7.0   # degrees; the hero image leans to the right


def main(a):
    global AMBIENT, KEY, FILL, RIM
    if a.light:
        AMBIENT, KEY, FILL, RIM = [float(x) for x in a.light.split(",")]
    bpy.ops.wm.open_mainfile(filepath=os.path.abspath(a.blend), load_ui=False)
    sc = setup_scene(a.engine)
    out = os.path.abspath(a.out)
    os.makedirs(out, exist_ok=True)
    body = bpy.data.objects["CH_Vie_Body"]
    paw = Vector(body["vie_paw_L"])
    R = a.res

    views = {
        "front": camera("C_Front", (0, 0, 0.49), 0, 0, ortho=1.42),
        "side": camera("C_Side", (0, 0, 0.49), 90, 0, ortho=1.42),
        "back": camera("C_Back", (0, 0, 0.49), 180, 0, ortho=1.42),
        "threequarter": camera("C_34", (0.0, 0, 0.47), 40, 12, lens=50, dist=2.35),
        "face": camera("C_Face", (0, 0, 0.52), 0, 0, ortho=0.60),
        "paw": camera("C_Paw", paw + Vector((0.0, 0, 0.01)), 18, 8, lens=85, dist=1.15),
    }
    # beauty: close to the concept hero camera (from Vie's right, a little above, slight roll)
    beauty = camera("C_Beauty", (0.0, 0, 0.50), -28, 7, lens=60, dist=2.25, roll=BEAUTY_ROLL)
    only = set(a.only.split(",")) if a.only else None

    def want(k):
        return only is None or k in only

    concept_views = ["c_front", "c_side", "c_back", "c_threequarter", "beauty"]
    paths = {k: os.path.join(out, k + ".png") for k in
             list(views) + concept_views + ["wire_front", "wire_threequarter", "prev120", "prev80"]}
    for k, cam in views.items():
        if want(k):
            render(cam, paths[k], R)
    if want("prev120"):
        render(views["threequarter"], paths["prev120"], 120)
    if want("prev80"):
        render(views["threequarter"], paths["prev80"], 80)

    # concept look: same cameras, concept lights; background and glow are added in the sheet
    use_look(sc, "concept")
    for k in ("c_front", "c_side", "c_back", "c_threequarter"):
        if want(k):
            render(views[k[2:]], paths[k], R)
    if want("beauty"):
        restore = pose_arms(body, BEAUTY_POSE, show_pads_to=direction(-28, 7))
        try:
            render(beauty, paths["beauty"], R)
        finally:
            restore()
    use_look(sc, "neutral")

    if want("front"):
        samples = sample_body(views["front"], paths["front"], {
            "lit_forehead": (-0.18, 0.78), "upper_left": (-0.28, 0.70), "belly": (0.0, 0.30),
            "belly_right": (0.22, 0.25), "right_edge": (0.35, 0.32), "lower_right": (0.30, 0.12)})
        log("palette samples (front)", samples, "targets", BODY_HEXES)
        with open(os.path.join(out, "palette_samples.json"), "w", encoding="utf-8") as f:
            json.dump({"samples": samples, "targets": BODY_HEXES,
                       "light": [AMBIENT, KEY, FILL, RIM], "engine": a.engine}, f, indent=2)

    if want("wire_front") or want("wire_threequarter"):
        sc.render.engine = "BLENDER_WORKBENCH"
        sc.display.shading.light = "STUDIO"
        sc.display.shading.color_type = "OBJECT"
        sc.display.render_aa = "16"
        for ob in [o for o in sc.objects if o.type == "MESH"]:
            ob.color = (0.86, 0.82, 0.93, 1)
            wire = ob.copy()
            wire.name = ob.name + "_wire"
            sc.collection.objects.link(wire)
            wire.parent = ob.parent
            wire.matrix_world = ob.matrix_world.copy()
            m = wire.modifiers.new("Wire", "WIREFRAME")
            m.thickness = 0.0016
            m.offset = 1.0
            m.use_replace = True
            m.use_even_offset = True
            wire.color = (0.20, 0.16, 0.26, 1)
        for k, cam in (("wire_front", views["front"]), ("wire_threequarter", views["threequarter"])):
            if want(k):
                render(cam, paths[k], R)

    if a.no_sheet:
        return
    if a.prev:
        compose_compare(out, paths, a)
    else:
        compose_sheet(out, paths, a)


def compose_sheet(out, paths, a):
    P, G, M, LBL = 440, 20, 24, 34
    cols, rows = 5, 2
    W = M * 2 + cols * P + (cols - 1) * G
    HEAD, FOOT = 78, 74
    H = HEAD + rows * (LBL + P) + (rows - 1) * G + FOOT + M
    canvas = np.empty((H, W, 3), np.float32)
    canvas[:] = rgb8(SHEET_BG)

    stats = {}
    if a.stats and os.path.exists(a.stats):
        with open(a.stats, encoding="utf-8") as f:
            stats = json.load(f)
    tris = stats.get("total", {}).get("tris", 0)
    tris_txt = "{:,}".format(tris).replace(",", ".")
    nobj = len(stats.get("objects", []))
    imgs = stats.get("images", [])
    tex = ", ".join("%s %dx%d" % (i["name"], i["size"][0], i["size"][1]) for i in imgs) or "-"
    eng = "EEVEE" if a.engine == "eevee" else "Cycles"

    panels = [
        ("front", "Ön (ortografik)"), ("side", "Yan (ortografik, sol profil)"), ("back", "Arka (ortografik)"),
        ("threequarter", "45° perspektif (50 mm)"), ("dark", "Warm Dark #2D2629 üzerinde"),
        ("face", "Yüz detayı"), ("paw", "Pati detayı (sol)"), ("wire_front", "Tel kafes, ön (Subdiv 1 teslim)"),
        ("wire_threequarter", "Tel kafes, 45°"), ("previews", "Okunurluk: 120 px ve 80 px"),
    ]
    texts = {k: (t, 20) for k, t in panels}
    texts["title"] = ("CH_Vie  ·  KL-014A ana model incelemesi", 34)
    cage = stats.get("body_cage", {})
    texts["foot1"] = ("Üçgen (değerlendirilmiş, Subdiv 1): %s   ·   Nesne: %d   ·   Materyal: %d   ·   Doku: %s"
                      % (tris_txt, nobj, len(stats.get("materials", [])), tex), 19)
    texts["foot2"] = ("Gövde kafesi: %s yüz, %s quad dışı, %s manifold dışı kenar   ·   Blender %s   ·   %s, Standard view transform"
                      % (cage.get("faces", "?"), cage.get("non_quads", "?"), cage.get("non_manifold_edges", "?"),
                         stats.get("blender", "?"), eng), 19)
    labels = make_labels(texts, out, W - 2 * M, 44)

    over(canvas, labels["title"], M, 16)
    for i, (key, _) in enumerate(panels):
        r, c = divmod(i, cols)
        x = M + c * (P + G)
        y = HEAD + r * (LBL + P + G)
        over(canvas, labels[key][5:5 + LBL, :P], x, y - 4)
        py = y + LBL
        if key == "previews":
            preview_panel(canvas, paths, x, py, P)
            continue
        src = paths["threequarter"] if key == "dark" else paths[key]
        img = downsample2(load(src))
        fill(canvas, x, py, P, P, WARM_DARK if key == "dark" else "F7F5F9")
        over(canvas, img, x, py)
    fy = HEAD + rows * (LBL + P) + (rows - 1) * G + 10
    over(canvas, labels["foot1"][4:40], M, fy)
    over(canvas, labels["foot2"][4:40], M, fy + 32)
    path = os.path.join(out, "review_sheet.png")
    save(canvas, path)
    log("sheet", path, canvas.shape)


# Concept board boxes (x0, y0, x1, y1) in vie-concept-v1.png pixels (1536 x 1024), labels left out.
REF_BOXES = {
    "ref_front": (608, 72, 724, 188), "ref_side": (716, 72, 832, 188), "ref_back": (817, 72, 933, 188),
    "ref_hero": (225, 30, 555, 360), "ref_state": (470, 580, 590, 700),
}


def resize(a, size):
    """Bilinear resize of an (h, w, c) array to (size, size)."""
    h, w = a.shape[:2]
    ys = np.clip((np.arange(size) + 0.5) * h / size - 0.5, 0, h - 1)
    xs = np.clip((np.arange(size) + 0.5) * w / size - 0.5, 0, w - 1)
    y0, x0 = np.floor(ys).astype(int), np.floor(xs).astype(int)
    y1, x1 = np.minimum(y0 + 1, h - 1), np.minimum(x0 + 1, w - 1)
    fy, fx = (ys - y0)[:, None, None], (xs - x0)[None, :, None]
    top = a[y0][:, x0] * (1 - fx) + a[y0][:, x1] * fx
    bot = a[y1][:, x0] * (1 - fx) + a[y1][:, x1] * fx
    return top * (1 - fy) + bot * fy


def resize_hw(a, H, W):
    """Bilinear resize of an (h, w, c) array to (H, W)."""
    h, w = a.shape[:2]
    ys = np.clip((np.arange(H) + 0.5) * h / H - 0.5, 0, h - 1)
    xs = np.clip((np.arange(W) + 0.5) * w / W - 0.5, 0, w - 1)
    y0, x0 = np.floor(ys).astype(int), np.floor(xs).astype(int)
    y1, x1 = np.minimum(y0 + 1, h - 1), np.minimum(x0 + 1, w - 1)
    fy, fx = (ys - y0)[:, None, None], (xs - x0)[None, :, None]
    top = a[y0][:, x0] * (1 - fx) + a[y0][:, x1] * fx
    bot = a[y1][:, x0] * (1 - fx) + a[y1][:, x1] * fx
    return top * (1 - fy) + bot * fy


def bbox(mask):
    rows, cols = np.where(mask.sum(axis=1) > 2)[0], np.where(mask.sum(axis=0) > 2)[0]
    if not len(rows) or not len(cols):
        return None
    return cols[0], rows[0], cols[-1] + 1, rows[-1] + 1


def ref_subject_box(crop):
    """Character box inside a concept crop: pixels clearly brighter than the dark board background."""
    lum = crop[..., :3].mean(axis=2)
    border = np.concatenate([lum[0], lum[-1], lum[:, 0], lum[:, -1]])
    return bbox(lum > np.median(border) + 0.16)


def fit_panel(img, box, P):
    """Scale and move a transparent render so its subject box matches box (x0, y0, x1, y1, panel px)."""
    sb = bbox(img[..., 3] > 0.5)
    pm = img.copy()
    pm[..., :3] *= pm[..., 3:4]
    s = (box[3] - box[1]) / float(sb[3] - sb[1])
    h, w = img.shape[:2]
    H, W = max(1, int(round(h * s))), max(1, int(round(w * s)))
    pm = resize_hw(pm, H, W)
    cx, cy = (sb[0] + sb[2]) / 2 * s, (sb[1] + sb[3]) / 2 * s
    ox, oy = int(round((box[0] + box[2]) / 2 - cx)), int(round((box[1] + box[3]) / 2 - cy))
    panel = np.zeros((P, P, 4), np.float32)
    x0, y0 = max(0, ox), max(0, oy)
    x1, y1 = min(P, ox + W), min(P, oy + H)
    if x1 > x0 and y1 > y0:
        panel[y0:y1, x0:x1] = pm[y0 - oy:y1 - oy, x0 - ox:x1 - ox]
    a = panel[..., 3:4]
    panel[..., :3] = np.where(a > 1e-6, panel[..., :3] / np.maximum(a, 1e-6), 0)
    return panel


def blur(a, r):
    """Approximately gaussian blur of a 2D array: three box blurs (separable, via cumulative sums)."""
    k = 2 * r + 1
    for _ in range(3):
        c = np.cumsum(np.pad(a, ((r + 1, r), (0, 0)), mode="edge"), axis=0)
        a = (c[k:] - c[:-k]) / k
        c = np.cumsum(np.pad(a, ((0, 0), (r + 1, r)), mode="edge"), axis=1)
        a = (c[:, k:] - c[:, :-k]) / k
    return a


GLOW = "E2C4F2"   # lavender-pink halo of the concept board, a post effect of the sheet only


def concept_panel(canvas, img, x, y, P):
    """Warm Dark background, a soft lavender-pink halo from the silhouette (post effect), then the render."""
    fill(canvas, x, y, P, P, WARM_DARK)
    alpha = img[..., 3]
    halo = 0.55 * blur(alpha, max(2, P // 40)) + 0.30 * blur(alpha, max(4, P // 14))
    region = canvas[y:y + P, x:x + P]
    region[...] = region + (rgb8(GLOW) - region) * np.clip(halo, 0, 1)[..., None] * 0.85
    over(canvas, img, x, y)


CUR, PREV = "V5", "V4"   # version on the comparison sheet, and the archived one it is set against


def compose_compare(out, paths, a):
    """One sheet: front, side, back, 45 degrees and hero for the concept, the archived previous version (PREV)
    and the current one (CUR), both in the concept look at the concept's scale; then face, paw, wire and the
    small previews for PREV and CUR."""
    P, G, M, LBL = 440, 20, 24, 34
    cols, rows = 5, 5
    W = M * 2 + cols * P + (cols - 1) * G
    HEAD, FOOT = 78, 74
    H = HEAD + rows * (LBL + P) + (rows - 1) * G + FOOT + M
    canvas = np.empty((H, W, 3), np.float32)
    canvas[:] = rgb8(SHEET_BG)

    ref = load(os.path.abspath(a.ref))
    prev = os.path.abspath(a.prev)
    st3, st2 = {}, {}
    for path, d in ((a.stats, st3), (os.path.join(prev, "stats.json"), st2)):
        if path and os.path.exists(path):
            with open(path, encoding="utf-8") as f:
                d.update(json.load(f))

    def size_txt(st):
        s = st.get("size_xyz", [0, 0, 0])
        return "%.2f x %.2f x %.2f" % tuple(s)

    # concept crops at panel size, and the box their character fills: the concept-look row matches it
    refs, boxes = {}, {}
    for key, box in REF_BOXES.items():
        x0, y0, x1, y1 = box
        img = resize(ref[y0:y1, x0:x1], P)
        img[..., 3] = 1.0
        refs[key], boxes[key] = img, ref_subject_box(img)
    log("concept subject boxes (panel px)", boxes)

    prev_paths = {k: os.path.join(prev, os.path.basename(p)) for k, p in paths.items()}

    def concept_row(v, src):
        return [("concept", ("c_front", "ref_front", src), "%s · Ön (konsept ışığı)" % v),
                ("concept", ("c_side", "ref_side", src), "%s · Yan (konsept ışığı)" % v),
                ("concept", ("c_back", "ref_back", src), "%s · Arka (konsept ışığı)" % v),
                ("concept", ("c_threequarter", "ref_front", src), "%s · 3/4, 45° (konsept ışığı)" % v),
                ("concept", ("beauty", "ref_hero", src), "%s · hero (geçici poz)" % v)]

    def detail_row(v, src):
        return [("plain", ("face", src), "%s · yüz detayı" % v), ("plain", ("paw", src), "%s · pati detayı (sol)" % v),
                ("plain", ("wire_front", src), "%s · tel kafes, ön" % v),
                ("plain", ("wire_threequarter", src), "%s · tel kafes, 45°" % v),
                ("previews", src, "%s · 120 px ve 80 px" % v)]

    grid = [
        [("ref", "ref_front", "Konsept · Ön"), ("ref", "ref_side", "Konsept · Yan"),
         ("ref", "ref_back", "Konsept · Arka"), ("ref", "ref_state", "Konsept · mutlu durum (3/4 görünüm yok)"),
         ("ref", "ref_hero", "Konsept · hero")],
        concept_row(PREV + " (arşiv)", prev_paths),
        concept_row(CUR, paths),
        detail_row(PREV + " (arşiv)", prev_paths),
        detail_row(CUR, paths),
    ]
    texts = {}
    for r, row in enumerate(grid):
        for c, (_, _, t) in enumerate(row):
            texts["p%d_%d" % (r, c)] = (t, 20)
    texts["title"] = ("CH_Vie  ·  KL-014A Revizyon %s: konsept, %s ve %s karşılaştırması" % (CUR, PREV, CUR), 34)
    cage = st3.get("body_cage", {})
    texts["foot1"] = ("2. ve 3. satır: konsept karakter yüksekliğine ölçeklendi, Warm Dark zemin ve hale sayfada eklendi (post efekt)  ·  "
                      "boyut (kollar dahil, G x D x Y m): %s %s  →  %s %s" % (PREV, size_txt(st2), CUR, size_txt(st3)), 19)
    texts["foot2"] = ("%s: %s üçgen (Subdiv 1), gövde kafesi %s yüz, %s quad dışı, %s manifold dışı kenar · Blender %s · EEVEE, Standard"
                      % (CUR, "{:,}".format(st3.get("total", {}).get("tris", 0)).replace(",", "."), cage.get("faces", "?"),
                         cage.get("non_quads", "?"), cage.get("non_manifold_edges", "?"), st3.get("blender", "?")), 19)
    labels = make_labels(texts, out, W - 2 * M, 44)

    over(canvas, labels["title"], M, 16)
    for r, row in enumerate(grid):
        for c, (kind, key, _) in enumerate(row):
            x = M + c * (P + G)
            y = HEAD + r * (LBL + P + G)
            over(canvas, labels["p%d_%d" % (r, c)][5:5 + LBL, :P], x, y - 4)
            py = y + LBL
            if kind == "previews":
                preview_panel(canvas, key, x, py, P)
                continue
            if kind == "ref":
                over(canvas, refs[key], x, py)
                continue
            if kind == "concept":
                view, refkey, src = key
                concept_panel(canvas, fit_panel(load(src[view]), boxes[refkey], P), x, py, P)
                continue
            view, src = key
            fill(canvas, x, py, P, P, "F7F5F9")
            over(canvas, downsample2(load(src[view])), x, py)
    fy = HEAD + rows * (LBL + P) + (rows - 1) * G + 10
    over(canvas, labels["foot1"][4:40], M, fy)
    over(canvas, labels["foot2"][4:40], M, fy + 32)
    path = os.path.join(out, "review_sheet_%s.png" % CUR.lower())
    save(canvas, path)
    log("compare sheet", path, canvas.shape)


def preview_panel(canvas, paths, x, y, P):
    p120, p80 = load(paths["prev120"]), load(paths["prev80"])
    p80x2 = np.repeat(np.repeat(p80, 2, axis=0), 2, axis=1)
    for half, bg in ((0, "F7F5F9"), (1, WARM_DARK)):
        hy = y + half * (P // 2)
        fill(canvas, x, hy, P, P // 2, bg)
        top = hy + (P // 2 - 160) // 2
        over(canvas, p120, x + 14, top + 20)
        over(canvas, p80, x + 14 + 120 + 18, top + 40)
        over(canvas, p80x2, x + 14 + 120 + 18 + 80 + 18, top)


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    here = os.path.dirname(os.path.abspath(__file__))
    p = argparse.ArgumentParser()
    p.add_argument("--blend", default=os.path.join(os.path.dirname(here), "CH_Vie_master.blend"))
    p.add_argument("--out", required=True)
    p.add_argument("--stats", default="")
    p.add_argument("--engine", default="eevee", choices=["eevee", "cycles"])
    p.add_argument("--res", type=int, default=880)
    p.add_argument("--only", default="")
    p.add_argument("--light", default="", help="ambient,key,fill,rim")
    p.add_argument("--no-sheet", action="store_true")
    p.add_argument("--prev", default="", help="folder of the archived previous version (PREV): writes the concept comparison sheet")
    p.add_argument("--ref", default="design/references/vie-concept-v1.png")
    main(p.parse_args(argv))
