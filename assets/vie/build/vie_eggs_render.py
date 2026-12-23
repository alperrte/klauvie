"""KL-014E review renders: Easter Eggs, companions and interactions (Blender EEVEE, headless).

    blender --background --factory-startup --offline-mode --python vie_eggs_render.py -- \
        --out <review dir> --ffmpeg <ffmpeg.exe> [--eggs E01_Heart,E04_CatChase] [--skip-videos] [--skip-stills]

Opens CH_Vie_anim.blend as input only and never saves it. Companions, the heart and the E08 star are built in a
temporary collection from the same builders and tracks as their GLBs (vie_companions.py, vie_anim_eggs.eggs()).
Writes, into --out:
  <egg>.mp4                one per Easter Egg (960 x 536, 30 fps)
  Vie_eggs_all.mp4         the 11 eggs one after another
  Vie_interactions.mp4     drag stretch, hold, release rebound, head pat, sleep -> wake on click
  <egg>_test.png           the egg's test frame (as vie_anim_export TESTS)
  companions_compare.png   cat, dog and bird next to Vie, close-ups and 80 px light/dark
  readability_80_120_150.png  every egg's test frame at 80/120/150 px on a light and a dark desktop
Views: solo eggs that stay in place get the core body + face views; eggs that move get a fixed stage view of
the safe band + a face view that follows Vie; chases get one wide view with the companion."""

import argparse
import importlib.util
import json
import math
import os
import shutil
import subprocess
import sys

import bpy
import numpy as np
from mathutils import Vector

HERE = os.path.dirname(os.path.abspath(__file__))
ASSET_DIR = os.path.dirname(HERE)


def load_mod(name):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, name + ".py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


AR = load_mod("vie_anim_render")       # draw_text, time_bar, cue_texts, encode, render_rect, manifests
EG = load_mod("vie_anim_eggs")
X = load_mod("vie_anim_export")
core, CP = EG.core, EG.CP
RR = core.RR
vr = RR.vr

FPS = 30
RES = 480
TOP = 56
W, H = 2 * RES, RES + TOP
BG_BODY, BG_FACE, BG_STAGE, BG_WIDE = "F7F5F9", "F1EEF4", "EFECF3", "ECE8F1"
LIGHT, DARK = "F3F1F6", "2B2A31"
EGG_ORDER = ["E01_Heart", "E02_SleepAccident", "E03_CuriousCursor", "E04_CatChase", "E05_DogChase",
             "E06_BirdChase", "E07_GhostTrick", "E08_StarPlay", "E09_ClickWave", "E10_Tickle", "E11_ShortFlight"]
TR = {"E01_Heart": "Kalp", "E02_SleepAccident": "Uykuda kayma", "E03_CuriousCursor": "Meraklı imleç",
      "E04_CatChase": "Kedi kovalama", "E05_DogChase": "Köpek kovalama", "E06_BirdChase": "Kuş kovalama",
      "E07_GhostTrick": "Hayalet numarası", "E08_StarPlay": "Yıldız oyunu", "E09_ClickWave": "Tık selamı",
      "E10_Tickle": "Gıdıklanma", "E11_ShortFlight": "Kısa uçuş"}
# interactions video: (clip, first frame, last frame, extra hold frames on the last frame)
INTERACTIONS = [("I01_DragStretch", 1, 8, 18), ("I02_ReleaseRebound", 1, 24, 8), ("I03_HeadPat", 1, 40, 8),
                ("A06_Sleep_Breath", 1, 45, 0), ("A06_Wake", 1, None, 6)]
INTER_LABEL = {"I01_DragStretch": "I01 sürükle: jöle esneme", "I02_ReleaseRebound": "I02 bırak: geri sekme",
               "I03_HeadPat": "I03 başını okşama", "A06_Sleep_Breath": "uyku (A06_Sleep_Breath)",
               "A06_Wake": "uyurken tık: A06_Wake (yeniden kullanım)"}


def log(*a):
    print("[vie_eggs_render]", *a)
    sys.stdout.flush()


# ---------------------------------------------------------------- extras (companions, heart, star)

def set_alpha(objs, alpha):
    """Fade the materials of the given objects (heart fade-out)."""
    for o in objs:
        if o.type != "MESH":
            continue
        for m in o.data.materials:
            try:
                m.surface_render_method = "BLENDED"
            except (AttributeError, TypeError):
                m.blend_method = "BLEND"
            bsdf = next(nd for nd in m.node_tree.nodes if nd.type == "BSDF_PRINCIPLED")
            bsdf.inputs["Alpha"].default_value = alpha


def interp(keys, N, default=1.0):
    if not keys:
        return np.full(N, default)
    T = np.array([k[0] for k in keys], float)
    V = np.array([k[1] for k in keys], float)
    return np.interp(np.arange(1, N + 1, dtype=float), T, V)


def build_extras(coll, clip, N):
    """Companion / heart / star objects for one egg, keyed on frames 1..N. Returns a dict of what was built."""
    egg = clip.get("egg", {})
    _, ch = core.sample(clip)
    vie_loc = np.array([core.root_loc(ch, i) for i in range(N)])
    out = {"vie_loc": vie_loc, "objs": [], "comp": None, "heart": None, "fade": None,
           "opacity": EG.opacity_curve(egg["opacity"], N) if "opacity" in egg else None}
    if "companion" in egg:
        cp = egg["companion"]
        c = CP.BUILDERS[cp["kind"]](coll)
        CP.animate(c, EG.sampled_track(cp["track"], N), N, vie_loc, cp.get("seed", 0))
        out["comp"] = c
        out["comp_track"] = EG.sampled_track(cp["track"], N)
        out["objs"] += CP.all_objects(c)
    fx = egg.get("fx")
    if fx and fx["kind"] == "heart":
        c = CP.BUILDERS["heart"](coll)
        CP.animate_heart(c, EG.sampled_track(fx["track"], N), N)
        out["heart"] = CP.all_objects(c)
        out["objs"] += out["heart"]
        out["fade"] = interp([(1, 1.0)] + [tuple(k) for k in fx.get("fade", [])], N)
    if fx and fx["kind"] == "star":
        ob = bpy.data.objects.new("E08_Star", core.star_mesh("E08_Star", 0.07, core.STAR_COLORS[2], core.STAR_RIMS[2]))
        coll.objects.link(ob)
        tr = EG.sampled_track(fx["track"], N)
        for i in range(N):
            s = max(0.0, float(tr["scale"][i]))
            ob.location = (tr["x"][i], tr["y"][i], tr["z"][i])
            ob.scale = (s, s, s)
            ob.rotation_euler = (0, math.radians(tr["spin"][i]), 0)
            for p in ("location", "scale", "rotation_euler"):
                ob.keyframe_insert(p, frame=i + 1)
        out["objs"].append(ob)
    return out


def clear(coll):
    for o in list(coll.objects):
        bpy.data.objects.remove(o)


def pose_frame(arm, clip, f, ex):
    RR.use_action(arm, clip, f)
    if ex and ex["heart"] is not None:
        set_alpha(ex["heart"], float(ex["fade"][f - 1]))
        bpy.context.view_layer.update()


def render_img(cam, w, h, tmp, opacity=1.0):
    AR.render_rect(cam, tmp, w, h)
    img = vr.load(tmp)
    if opacity < 1.0:
        img[..., 3] *= opacity
    return img


# ---------------------------------------------------------------- per-egg videos

def view_kind(man):
    sa = man["safe_area"]
    if any(a["role"] in ("cat", "dog", "bird") for a in man.get("assets", [])):
        return "wide"
    span = max(sa["vie_root_x_m"][1] - sa["vie_root_x_m"][0], sa["vie_root_z_m"][1] - sa["vie_root_z_m"][0])
    return "stage" if span > 0.12 else "body"


def wide_window(man):
    """Orthographic window (centre x, centre z, width) holding Vie's silhouette and the companion's path."""
    sa = man["safe_area"]
    x0 = min(sa["vie_silhouette_x_m"][0], sa["companion_x_m"][0]) - 0.2
    x1 = max(sa["vie_silhouette_x_m"][1], sa["companion_x_m"][1]) + 0.2
    z1 = max(sa["vie_silhouette_z_m"][1], sa["companion_z_m"][1]) + 0.15
    w = max(x1 - x0, 2.0 * (z1 + 0.15), 2.6)
    return (x0 + x1) / 2, w / 4 - 0.15, w


def cameras(kind, man=None):
    if kind == "wide":     # one orthographic view of the whole chase, 2:1
        cx, cz, w = wide_window(man)
        return {"wide": vr.camera("E_Wide", (cx, 0, cz), -8, 4, ortho=w, dist=8.0)}
    face = vr.camera("E_Face", (0, 0, 0.55), -16, 4, lens=70, dist=2.1)
    if kind == "stage":    # the whole safe band (root x +-0.85, z +-0.35) plus Vie's half width
        return {"left": vr.camera("E_Stage", (0, 0, 0.48), -12, 5, lens=50, dist=2.9 * 50 / 36), "face": face}
    return {"left": vr.camera("E_Body", (0, 0, 0.52), -16, 6, lens=50, dist=2.7), "face": face}


def render_egg(out, ffmpeg, arm, sc, clip, man, coll, label_text, frames_dir, start_n=0, tests=None):
    N = man["frames"]
    kind = view_kind(man)
    cams = cameras(kind, man)
    face = cams.get("face")
    face_base = face.location.copy() if face else None
    clear(coll)
    ex = build_extras(coll, clip, N)
    labels = vr.make_labels({"t": (label_text, 24)}, out, W, 44)
    cuel = vr.make_labels(AR.cue_texts({clip["name"]: man}, [clip["name"]]), out, W, 30)
    tmp = os.path.join(out, "_egg_tmp.png")
    n = start_n
    for i in range(N):
        f = i + 1
        pose_frame(arm, clip["name"], f, ex)
        op = float(ex["opacity"][i]) if ex["opacity"] is not None else 1.0
        canvas = RR.new_canvas(W, H)
        if kind == "wide":
            vr.fill(canvas, 0, TOP, W, RES, BG_WIDE)
            vr.over(canvas, render_img(cams["wide"], W, RES, tmp, op), 0, TOP)
        else:
            rw = AR.root_world(arm)
            face.location = face_base + Vector((rw.x, rw.y, 0.6 * rw.z))
            bpy.context.view_layer.update()
            vr.fill(canvas, 0, TOP, RES, RES, BG_STAGE if kind == "stage" else BG_BODY)
            vr.fill(canvas, RES, TOP, RES, RES, BG_FACE)
            vr.over(canvas, render_img(cams["left"], RES, RES, tmp, op), 0, TOP)
            vr.over(canvas, render_img(face, RES, RES, tmp, op), RES, TOP)
        RR.over_clip(canvas, labels["t"][4:44, :W - 260], 14, 4)
        AR.draw_text(canvas, "f %d/%d" % (f, N), W - 230, 14)
        AR.time_bar(canvas, 14, TOP - 8, W - 28, i, N, man["cues"])
        cues = man["cues"]
        for j, c in enumerate(cues):
            end = min(c["frame"] + 14, cues[j + 1]["frame"] if j + 1 < len(cues) else 10 ** 6)
            if c["frame"] <= f < end:
                RR.over_clip(canvas, cuel["%s_%d" % (clip["name"], c["frame"])], 10, TOP + RES - 40, W - 20)
        n += 1
        vr.save(canvas, os.path.join(frames_dir, "f%05d.png" % n))
        if tests is not None and f == tests.get(clip["name"]):
            shutil.copy(os.path.join(frames_dir, "f%05d.png" % n), os.path.join(out, clip["name"] + "_test.png"))
    clear(coll)
    for cam in cams.values():
        bpy.data.objects.remove(cam)
    if os.path.exists(tmp):
        os.remove(tmp)
    log(clip["name"], kind, N, "frames")
    return n


def videos(out, ffmpeg, arm, sc, clips, mans, coll, want):
    tests = dict(X.X.TESTS)
    made = []
    for name in EGG_ORDER:
        if name not in want:
            continue
        d = os.path.join(out, "_frames_" + name)
        shutil.rmtree(d, ignore_errors=True)
        os.makedirs(d)
        man = mans[name]
        text = "%s · %s   %d kare, %.2f s" % (name, TR[name], man["frames"], man["duration_s"])
        render_egg(out, ffmpeg, arm, sc, clips[name], man, coll, text, d, tests=tests)
        AR.encode(ffmpeg, d, os.path.join(out, name + ".mp4"))
        shutil.rmtree(d)
        made.append(name)
    if all(os.path.exists(os.path.join(out, e + ".mp4")) for e in EGG_ORDER):
        lst = os.path.join(out, "_concat.txt")
        with open(lst, "w", encoding="utf-8") as fh:
            for e in EGG_ORDER:
                fh.write("file '%s'\n" % os.path.join(out, e + ".mp4").replace("\\", "/"))
        subprocess.run([ffmpeg, "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", lst, "-c", "copy",
                        os.path.join(out, "Vie_eggs_all.mp4")], check=True)
        os.remove(lst)
        log("mp4", os.path.join(out, "Vie_eggs_all.mp4"))
    return made


def interactions_video(out, ffmpeg, arm, sc, mans):
    d = os.path.join(out, "_frames_inter")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    cams = cameras("body")
    labels = vr.make_labels({k: (v + "   (%s)" % k, 24) for k, v in INTER_LABEL.items()}, out, W, 44)
    tmp = os.path.join(out, "_egg_tmp.png")
    total = sum(((l if l else mans[c]["frames"]) - s + 1 + hold) for c, s, l, hold in INTERACTIONS)
    n = 0
    for clip, s, l, hold in INTERACTIONS:
        last = l if l else mans[clip]["frames"]
        frames = list(range(s, last + 1)) + [last] * hold
        for f in frames:
            RR.use_action(arm, clip, f)
            canvas = RR.new_canvas(W, H)
            vr.fill(canvas, 0, TOP, RES, RES, BG_BODY)
            vr.fill(canvas, RES, TOP, RES, RES, BG_FACE)
            vr.over(canvas, render_img(cams["left"], RES, RES, tmp), 0, TOP)
            vr.over(canvas, render_img(cams["face"], RES, RES, tmp), RES, TOP)
            RR.over_clip(canvas, labels[clip][4:44, :W - 260], 14, 4)
            AR.draw_text(canvas, "f %d/%d" % (f, mans[clip]["frames"]), W - 230, 14)
            AR.time_bar(canvas, 14, TOP - 8, W - 28, n, total, [])
            n += 1
            vr.save(canvas, os.path.join(d, "f%05d.png" % n))
        log("interactions", clip, len(frames), "frames")
    for cam in cams.values():
        bpy.data.objects.remove(cam)
    if os.path.exists(tmp):
        os.remove(tmp)
    AR.encode(ffmpeg, d, os.path.join(out, "Vie_interactions.mp4"))
    shutil.rmtree(d)


# ---------------------------------------------------------------- stills

def small(cam_target, ortho, px, tmp, opacity=1.0):
    """Front-ish orthographic render at 2x, box-downsampled to px (what a px-tall widget shows)."""
    cam = vr.camera("E_Small", cam_target, -10, 4, ortho=ortho, dist=6.0)
    img = render_img(cam, 2 * px, 2 * px, tmp, opacity)
    bpy.data.objects.remove(cam)
    return vr.downsample2(img)


def readability(out, arm, sc, clips, mans, coll):
    tests = dict(X.X.TESTS)
    sizes = (80, 120, 150)
    pad, lab_w = 10, 250
    cell = max(sizes) + pad
    Wd = lab_w + 2 * (sum(sizes) + pad * len(sizes)) + pad * 3
    Hd = 70 + len(EGG_ORDER) * cell + pad
    canvas = RR.new_canvas(Wd, Hd)
    texts = {"title": ("KL-014E okunurluk: her yumurtanın test karesi 80 / 120 / 150 px, açık ve koyu masaüstü", 22)}
    texts.update({e: ("%s · %s  f%d" % (e[:3], TR[e], tests[e]), 20) for e in EGG_ORDER})
    labels = vr.make_labels(texts, out, max(lab_w, 900), 34)
    RR.over_clip(canvas, labels["title"], 12, 14)
    tmp = os.path.join(out, "_small_tmp.png")
    xd = lab_w + pad + sum(sizes) + pad * len(sizes) + pad
    vr.fill(canvas, lab_w, 56, xd - lab_w, Hd - 56, LIGHT)
    vr.fill(canvas, xd, 56, Wd - xd, Hd - 56, DARK)
    for r, name in enumerate(EGG_ORDER):
        clip, man = clips[name], mans[name]
        N, f = man["frames"], tests[name]
        clear(coll)
        ex = build_extras(coll, clip, N)
        pose_frame(arm, name, f, ex)
        op = float(ex["opacity"][f - 1]) if ex["opacity"] is not None else 1.0
        rl = ex["vie_loc"][f - 1]
        cx, cz, ortho = rl[0], rl[2] + 0.48, 1.45
        if ex["comp"] is not None:                     # frame Vie and its companion together
            tr = ex["comp_track"]
            px_, pz_ = tr["x"][f - 1], tr["z"][f - 1]
            x0, x1 = min(rl[0] - 0.55, px_ - 0.3), max(rl[0] + 0.55, px_ + 0.3)
            z0, z1 = min(rl[2] - 0.02, pz_ - 0.05), max(rl[2] + 1.0, pz_ + 0.35)
            cx, cz = (x0 + x1) / 2, (z0 + z1) / 2
            ortho = max(1.45, x1 - x0 + 0.1, z1 - z0 + 0.1)
        y = 66 + r * cell
        RR.over_clip(canvas, labels[name], 8, y + 30, lab_w - 10)
        for dark, x0 in ((False, lab_w + pad), (True, xd + pad)):
            x = x0
            for s in sizes:
                img = small((cx, 0, cz), ortho, s, tmp, op)
                vr.over(canvas, img, x, y + (max(sizes) - s))
                x += s + pad
    clear(coll)
    if os.path.exists(tmp):
        os.remove(tmp)
    path = os.path.join(out, "readability_80_120_150.png")
    vr.save(canvas, path)
    log("still", path)


def companions_compare(out, arm, sc, coll):
    RR.use_action(arm, "REST", 1)
    clear(coll)
    lineup = {}
    for kind, x, yaw in (("cat", 0.78, -20), ("dog", 1.35, -20), ("bird", -0.78, 20)):
        c = CP.BUILDERS[kind](coll)
        c["root"].location = (x, 0.05, 0.42 if kind == "bird" else 0.0)
        c["root"].rotation_euler = (0, 0, math.radians(yaw))
        lineup[kind] = c
    bpy.context.view_layer.update()
    tris = {k: CP.tris(CP.all_objects(c)) for k, c in lineup.items()}
    calls = {k: CP.draw_calls(c) for k, c in lineup.items()}
    P = 360
    SMALL = (80, 150)                       # Vie's on-screen height in px
    span_w, span_h, span_cx, span_cz = 2.75, 1.15, 0.28, 0.5
    sizes = {h: (int(round(span_w * h / 0.955)), int(round(span_h * h / 0.955))) for h in SMALL}
    Wd = 3 * P + 4 * 12
    Hd = 56 + 34 + 360 + 12 + P + 12 + sum(34 + sizes[h][1] + 16 for h in SMALL) + 12
    canvas = RR.new_canvas(Wd, Hd)
    names = {"cat": "Kedi CP_Cat, şeftali", "dog": "Köpek CP_Dog, krem/karamel", "bird": "Kuş CP_Bird, mint"}
    texts = {"title": ("KL-014E yardımcı karakterler: Vie ile ölçek, yakın plan, küçük boyutta okunurluk", 22),
             "lineup": ("Vie (0.955 m) ile yan yana: kuş, Vie, kedi, köpek", 20)}
    for h in SMALL:
        texts["s%d" % h] = ("Vie %d px boyunda (açık ve koyu masaüstü)" % h, 20)
    for k in lineup:
        texts[k] = ("%s · %d tris · %d çizim" % (names[k], tris[k], calls[k]), 15)
    labels = vr.make_labels(texts, out, Wd, 34)
    RR.over_clip(canvas, labels["title"], 12, 14)
    tmp = os.path.join(out, "_cmp_tmp.png")
    # lineup
    cam = vr.camera("C_Line", (span_cx, 0, 0.48), -12, 6, ortho=3.45, dist=8.0)
    y = 56
    RR.over_clip(canvas, labels["lineup"], 12, y)
    vr.fill(canvas, 12, y + 34, Wd - 24, 360, BG_BODY)
    vr.over(canvas, render_img(cam, Wd - 24, 360, tmp), 12, y + 34)
    bpy.data.objects.remove(cam)
    # close-ups: everything but the companion hidden
    y += 34 + 360 + 12
    meshes = [o for o in sc.objects if o.type == "MESH"]
    for j, k in enumerate(("cat", "dog", "bird")):
        mine = set(CP.all_objects(lineup[k]))
        for o in meshes:
            o.hide_render = o not in mine
        r = lineup[k]["root"].location
        tz = r.z + (0.02 if k == "bird" else 0.15)
        cam = vr.camera("C_" + k, (r.x, r.y, tz), -28, 14, lens=70, dist=0.9 if k == "bird" else 1.25)
        x = 12 + j * (P + 12)
        vr.fill(canvas, x, y, P, P, BG_FACE)
        vr.over(canvas, render_img(cam, P, P, tmp), x, y)
        RR.over_clip(canvas, labels[k], x + 6, y + P - 30, P - 12)
        bpy.data.objects.remove(cam)
    for o in meshes:
        o.hide_render = False
    # small sizes, light and dark: the same lineup through an orthographic camera, rendered at 2x and reduced
    y += P + 12
    for h in SMALL:
        w_px, h_px = sizes[h]
        RR.over_clip(canvas, labels["s%d" % h], 12, y)
        y += 34
        cam = vr.camera("C_Small", (span_cx, 0, span_cz), -10, 4, ortho=span_w, dist=8.0)
        img = vr.downsample2(render_img(cam, 2 * w_px, 2 * h_px, tmp))
        bpy.data.objects.remove(cam)
        for col, bg in enumerate((LIGHT, DARK)):
            x = 12 + col * (w_px + 36)
            vr.fill(canvas, x, y - 6, w_px + 24, h_px + 12, bg)
            vr.over(canvas, img, x + 12, y)
        y += h_px + 16
    clear(coll)
    if os.path.exists(tmp):
        os.remove(tmp)
    path = os.path.join(out, "companions_compare.png")
    vr.save(canvas, path)
    log("still", path, tris, calls)
    return tris


# ---------------------------------------------------------------- main

def main(a):
    blend = os.path.abspath(a.blend)
    if os.path.basename(blend) in ("CH_Vie_master.blend", "CH_Vie_rig.blend"):
        raise RuntimeError("review renders read CH_Vie_anim.blend only")
    # the rig is read (never saved) only for the rest data core.sample needs to resample Vie's root path
    core.prepare(os.path.join(ASSET_DIR, "CH_Vie_rig.blend"))
    bpy.ops.wm.open_mainfile(filepath=blend, load_ui=False)
    sc = vr.setup_scene("eevee")
    RR.eevee(sc, a.samples)
    sc.render.fps = FPS
    out = os.path.abspath(a.out)
    os.makedirs(out, exist_ok=True)
    arm = bpy.data.objects["CH_Vie_Rig"]
    mans = AR.manifests()
    clips = {c["name"]: c for c in EG.eggs()}
    coll = bpy.data.collections.new("TMP_eggs")
    sc.collection.children.link(coll)
    want = a.eggs.split(",") if a.eggs else EGG_ORDER
    if not a.skip_stills:
        companions_compare(out, arm, sc, coll)
        readability(out, arm, sc, clips, mans, coll)
    if not a.skip_videos:
        videos(out, a.ffmpeg, arm, sc, clips, mans, coll, want)
        if not a.eggs:
            interactions_video(out, a.ffmpeg, arm, sc, mans)
    log("done (blend not saved)")


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser()
    p.add_argument("--blend", default=os.path.join(ASSET_DIR, "CH_Vie_anim.blend"))
    p.add_argument("--out", required=True)
    p.add_argument("--ffmpeg", required=True)
    p.add_argument("--eggs", default="")
    p.add_argument("--samples", type=int, default=16)
    p.add_argument("--skip-videos", action="store_true")
    p.add_argument("--skip-stills", action="store_true")
    main(p.parse_args(argv))
