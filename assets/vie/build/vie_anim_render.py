"""KL-014D review renders: one MP4 per core animation (Blender EEVEE, headless).

    blender --background --factory-startup --offline-mode --python vie_anim_render.py -- \
        --out <review dir> --ffmpeg <ffmpeg.exe> [--groups A01_WakeUp,A02_NotificationPull] [--compare]

Opens CH_Vie_anim.blend as input only and never saves it. Per group: body view (fixed) and a face view that
follows Vie's root, a label with the clip name, a clip-local frame counter, a time bar with cue ticks and the
cue text while a cue plays. A02 gets a wide view with the stand-in panel and the screen edge, plus a 1x popup-
scale pass (0.00735 m per px) on a light and a dark desktop. --compare writes front orthographic stills for the
Blender vs Three.js check. Encoding uses ffmpeg (libx264, yuv420p)."""

import argparse
import importlib.util
import json
import os
import shutil
import subprocess
import sys

import bpy
import numpy as np
from bpy_extras.object_utils import world_to_camera_view
from mathutils import Vector

HERE = os.path.dirname(os.path.abspath(__file__))
ASSET_DIR = os.path.dirname(HERE)


def load_mod(name):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, name + ".py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


core = load_mod("vie_anim_core")
RR = core.RR
vr = RR.vr

FPS = 30
RES = 480
TOP = 56
BG_BODY, BG_FACE, BG_WIDE = "F7F5F9", "F1EEF4", "DCD7E2"
GROUPS = [
    ("A01_WakeUp", ["A01_WakeUp"]),
    ("A02_NotificationPull", ["A02_NotificationPull_In", "A02_NotificationPull_Hold", "A02_NotificationPull_Out"]),
    ("A03_Celebration", ["A03_Celebration"]),
    ("A04_Thinking", ["A04_Thinking_In", "A04_Thinking_Hold", "A04_Thinking_Out"]),
    ("A05_Depleted", ["A05_Depleted"]),
    ("A06_Sleep_Wake", ["A06_Sleep_In", "A06_Sleep_Breath", "A06_Wake"]),
    ("A07_CalmIdle", ["A07_Idle_Blink", "A07_Idle_Float", "A07_Idle_Tilt", "A07_Idle_Paw", "A07_Idle_Look"]),
    ("R01_ReadyToReview", ["R01_ReadyToReview"]),
]
COMPARE = [("REST", 1), ("A01_WakeUp", 58), ("A02_NotificationPull_Hold", 16), ("A03_Celebration", 20),
           ("A04_Thinking_Hold", 1), ("A05_Depleted", 60), ("A06_Sleep_Breath", 30), ("R01_ReadyToReview", 27)]
POP_X0 = -0.75   # left edge of the popup-scale window (m)
POP_STILLS = (16, 30, 40, 53, 70)
CMP_CAM = {"target": (0.0, 0.0, 0.5), "ortho_scale": 1.6, "res": 512, "dist": 5.0}


def log(*a):
    print("[vie_anim_render]", *a)
    sys.stdout.flush()


# ---------------------------------------------------------------- tiny bitmap digits (frame counter)

GLYPHS = {
    "0": "111101101101111", "1": "010110010010111", "2": "111001111100111", "3": "111001111001111",
    "4": "101101111001001", "5": "111100111001111", "6": "111100111101111", "7": "111001001001001",
    "8": "111101111101111", "9": "111101111001111", "/": "001001010100100", " ": "000000000000000",
    "f": "011100110100100", ".": "000000000000010", "s": "011100010001110",
}


def draw_text(canvas, text, x, y, scale=4, hexs=vr.INK):
    c = vr.rgb8(hexs)
    for ch in text:
        g = np.array([int(b) for b in GLYPHS[ch]], bool).reshape(5, 3)
        m = np.kron(g, np.ones((scale, scale), bool))
        h, w = m.shape
        canvas[y:y + h, x:x + w][m] = c
        x += 4 * scale
    return x


# ---------------------------------------------------------------- rendering helpers

def render_rect(cam, path, w, h):
    sc = bpy.context.scene
    sc.camera = cam
    sc.render.resolution_x, sc.render.resolution_y = w, h
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)


def root_world(arm):
    return arm.matrix_world @ arm.pose.bones["root"].matrix.translation


def clear(coll):
    for o in list(coll.objects):
        bpy.data.objects.remove(o)


def manifests(d=os.path.join(ASSET_DIR, "anim", "manifests")):
    out = {}
    for fn in os.listdir(d):
        if fn.endswith(".json") and fn != "index.json":
            with open(os.path.join(d, fn), encoding="utf-8") as f:
                m = json.load(f)
            out[m["clip"]] = m
    return out


def encode(ffmpeg, frames_dir, path, slow=1):
    vf = ["-vf", "setpts=%d*PTS" % slow, "-r", str(FPS)] if slow > 1 else []
    cmd = [ffmpeg, "-y", "-loglevel", "error", "-framerate", str(FPS), "-i", os.path.join(frames_dir, "f%05d.png"),
           *vf, "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "17", "-movflags", "+faststart", path]
    subprocess.run(cmd, check=True)
    log("mp4", path, os.path.getsize(path), "bytes")


def time_bar(canvas, x, y, w, i, n, cues):
    vr.fill(canvas, x, y, w, 4, "D9D3E0")
    vr.fill(canvas, x, y, max(1, int(w * i / max(1, n - 1))), 4, "8F7BB8")
    for c in cues:
        cx = x + int(w * (c["frame"] - 1) / max(1, n - 1))
        vr.fill(canvas, min(cx, x + w - 2), y - 4, 2, 12, "D2678A")


def cue_texts(mans, clips):
    t = {}
    for clip in clips:
        for c in mans[clip]["cues"]:
            key = "%s_%d" % (clip, c["frame"])
            t[key] = (("%s: \"%s\"" % (c["cue"], c["line"])) if "line" in c else c["cue"], 20)
    return t


# ---------------------------------------------------------------- groups

def render_group(out, ffmpeg, arm, sc, name, clips, mans):
    a02 = name.startswith("A02")
    frames_dir = os.path.join(out, "_frames_" + name)
    pop_dir = os.path.join(out, "_frames_pop_" + name)
    for d in (frames_dir, pop_dir):
        shutil.rmtree(d, ignore_errors=True)
        os.makedirs(d)
    WV = 2 * RES if a02 else 0                     # A02: wide view in front of the two standard views
    W, H = WV + (RES if a02 else 2 * RES), RES + TOP
    labels = vr.make_labels({c: ("%s   %d kare, %.2f s" % (c, mans[c]["frames"], mans[c]["duration_s"]), 24)
                             for c in clips}, out, W, 44)
    cuel = vr.make_labels(cue_texts(mans, clips), out, RES * 2, 30)

    body_cam = vr.camera("R_Body", (0, 0, 0.52), -16, 6, lens=50, dist=2.7)
    face_cam = vr.camera("R_Face", (0, 0, 0.55), -16, 4, lens=70, dist=2.1)
    face_base = face_cam.location.copy()
    wide_cam = vr.camera("R_Wide", (1.55, 0, 0.5), -8, 5, lens=35, dist=4.8) if a02 else None
    pop_w, pop_h = 592, 160                       # the screen edge (x 3.45 m) sits 21 px inside the right border
    pop_cam = None
    if a02:
        pop_cam = vr.camera("R_Pop", (POP_X0 + pop_w * core.POPUP_M_PER_PX / 2, 0, -0.10 + pop_h * core.POPUP_M_PER_PX / 2),
                            0, 0, ortho=pop_w * core.POPUP_M_PER_PX, dist=6.0)

    tmpc = bpy.data.collections.new("TMP_review")
    sc.collection.children.link(tmpc)
    n = 0
    tmp = {k: os.path.join(out, "_%s_%s.png" % (k, name)) for k in ("b", "f", "w", "p")}
    for clip in clips:
        man = mans[clip]
        N = man["frames"]
        clear(tmpc)
        if clip == "A03_Celebration":
            core.build_stars(tmpc, start=14)
        for i in range(N):
            f = i + 1
            RR.use_action(arm, clip, f)
            for o in [o for o in tmpc.objects if o.name.startswith("TMP_window")]:
                bpy.data.objects.remove(o)
            RR.window_panel(tmpc, arm)
            rw = root_world(arm)
            face_cam.location = face_base + Vector((rw.x, rw.y, 0.6 * rw.z))
            bpy.context.view_layer.update()
            canvas = RR.new_canvas(W, H)
            x0 = 0
            if a02:
                render_rect(wide_cam, tmp["w"], WV, RES)
                vr.fill(canvas, 0, TOP, WV, RES, BG_WIDE)
                vr.over(canvas, vr.load(tmp["w"]), 0, TOP)
                shade_offscreen(canvas, wide_cam, sc, 0, TOP, WV, RES)
                x0 = WV
                render_rect(face_cam, tmp["f"], RES, RES)
                vr.fill(canvas, x0, TOP, RES, RES, BG_FACE)
                vr.over(canvas, vr.load(tmp["f"]), x0, TOP)
                popup_frame(pop_dir, n + 1, pop_cam, tmp["p"], pop_w, pop_h)
            else:
                render_rect(body_cam, tmp["b"], RES, RES)
                render_rect(face_cam, tmp["f"], RES, RES)
                vr.fill(canvas, 0, TOP, RES, RES, BG_BODY)
                vr.fill(canvas, RES, TOP, RES, RES, BG_FACE)
                vr.over(canvas, vr.load(tmp["b"]), 0, TOP)
                vr.over(canvas, vr.load(tmp["f"]), RES, TOP)
            RR.over_clip(canvas, labels[clip][4:44, :W - 260], 14, 4)
            draw_text(canvas, "f %d/%d" % (f, N), W - 230, 14)
            time_bar(canvas, 14, TOP - 8, W - 28, i, N, man["cues"])
            cues = man["cues"]
            for j, c in enumerate(cues):
                end = min(c["frame"] + 14, cues[j + 1]["frame"] if j + 1 < len(cues) else 10 ** 6)
                if c["frame"] <= f < end:
                    RR.over_clip(canvas, cuel["%s_%d" % (clip, c["frame"])], 10, TOP + RES - 40, RES * 2 - 20)
            n += 1
            vr.save(canvas, os.path.join(frames_dir, "f%05d.png" % n))
        log(name, clip, N, "frames")
    clear(tmpc)
    bpy.data.collections.remove(tmpc)
    for p in tmp.values():
        if os.path.exists(p):
            os.remove(p)
    for cam in (body_cam, face_cam, wide_cam, pop_cam):
        if cam is not None:
            bpy.data.objects.remove(cam)

    encode(ffmpeg, frames_dir, os.path.join(out, name + ".mp4"))
    if a02:
        encode(ffmpeg, frames_dir, os.path.join(out, name + "_slow3x.mp4"), slow=3)
        encode(ffmpeg, pop_dir, os.path.join(out, name + "_popup_1x.mp4"))
        # 2x nearest-neighbour copy of the 1x popup pass, for reading the pixels (not a new render)
        subprocess.run([ffmpeg, "-y", "-loglevel", "error", "-i", os.path.join(out, name + "_popup_1x.mp4"),
                        "-vf", "scale=iw*2:ih*2:flags=neighbor", "-c:v", "libx264", "-pix_fmt", "yuv420p",
                        "-crf", "17", os.path.join(out, name + "_popup_2x.mp4")], check=True)
        for k in POP_STILLS:                           # peek, grip, tug, wave (frames of _In)
            shutil.copy(os.path.join(pop_dir, "f%05d.png" % k), os.path.join(out, name + "_popup_f%02d.png" % k))
    shutil.copy(os.path.join(frames_dir, "f%05d.png" % max(1, n // 2)), os.path.join(out, name + "_mid.png"))
    shutil.rmtree(frames_dir)
    shutil.rmtree(pop_dir)


def shade_offscreen(canvas, cam, sc, x, y, w, h):
    """Dim what lies right of the screen edge (x = SCREEN_EDGE_X on the panel plane) in the wide view."""
    sc.render.resolution_x, sc.render.resolution_y = w, h
    pts = [world_to_camera_view(sc, cam, Vector((core.SCREEN_EDGE_X, core.PANEL_YB, z))) for z in (-1.0, 2.0)]
    (u0, v0), (u1, v1) = (pts[0].x * w, (1 - pts[0].y) * h), (pts[1].x * w, (1 - pts[1].y) * h)
    rows = np.arange(h)
    edge = u0 + (rows - v0) * (u1 - u0) / (v1 - v0)
    cols = np.arange(w)[None, :]
    m = cols >= edge[:, None]
    region = canvas[y:y + h, x:x + w]
    region[m] = region[m] * 0.55 + vr.rgb8("4A4452") * 0.45
    line = np.abs(cols - edge[:, None]) < 1.5
    region[line] = vr.rgb8("D2678A")


def popup_frame(pop_dir, k, cam, tmp, w, h):
    """1x popup scale: the same frame through a front orthographic camera at 0.00735 m per px, composited on a
    light and a dark desktop; the screen edge (x = SCREEN_EDGE_X) and beyond is the monitor bezel."""
    render_rect(cam, tmp, w, h)
    img = vr.load(tmp)
    edge_px = int(round((core.SCREEN_EDGE_X - POP_X0) / core.POPUP_M_PER_PX))
    canvas = np.empty((2 * h, w, 3), np.float32)
    canvas[:h] = vr.rgb8("D6D2DC")
    canvas[h:] = vr.rgb8("2B2A31")
    vr.over(canvas, img, 0, 0)
    vr.over(canvas, img, 0, h)
    canvas[:, edge_px:] = vr.rgb8("101014")
    vr.save(canvas, os.path.join(pop_dir, "f%05d.png" % k))


def compare_stills(out, arm, sc):
    d = os.path.join(out, "compare")
    os.makedirs(d, exist_ok=True)
    cam = vr.camera("R_Cmp", CMP_CAM["target"], 0, 0, ortho=CMP_CAM["ortho_scale"], dist=CMP_CAM["dist"])
    for clip, f in COMPARE:
        RR.use_action(arm, clip, f)
        render_rect(cam, os.path.join(d, "blender_%s_f%d.png" % (clip, f)), CMP_CAM["res"], CMP_CAM["res"])
    with open(os.path.join(d, "compare_camera.json"), "w", encoding="utf-8") as fh:
        json.dump({"blender_camera": "orthographic front (looking +Y), Blender Z up", **CMP_CAM,
                   "poses": [{"clip": c, "frame": f} for c, f in COMPARE]}, fh, indent=2)
    bpy.data.objects.remove(cam)


def main(a):
    blend = os.path.abspath(a.blend)
    if os.path.basename(blend) in ("CH_Vie_master.blend", "CH_Vie_rig.blend"):
        raise RuntimeError("review renders read CH_Vie_anim.blend only")
    bpy.ops.wm.open_mainfile(filepath=blend, load_ui=False)
    sc = vr.setup_scene("eevee")
    RR.eevee(sc, a.samples)
    sc.render.fps = FPS
    out = os.path.abspath(a.out)
    os.makedirs(out, exist_ok=True)
    arm = bpy.data.objects["CH_Vie_Rig"]
    mans = manifests(a.manifests) if a.manifests else manifests()
    want = a.groups.split(",") if a.groups else [g for g, _ in GROUPS]
    for name, clips in GROUPS:
        if name in want:
            render_group(out, a.ffmpeg, arm, sc, name, clips, mans)
    if a.compare:
        compare_stills(out, arm, sc)
    log("done (blend not saved)")


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser()
    p.add_argument("--blend", default=os.path.join(ASSET_DIR, "CH_Vie_anim.blend"))
    p.add_argument("--out", required=True)
    p.add_argument("--ffmpeg", required=True)
    p.add_argument("--groups", default="")
    p.add_argument("--samples", type=int, default=16)
    p.add_argument("--compare", action="store_true")
    p.add_argument("--manifests", default="", help="manifest folder (default: assets/vie/anim/manifests)")
    main(p.parse_args(argv))
