"""KL-014D: deformation and contact checks for the core clips in CH_Vie_anim.blend.

Headless:
  blender --background --factory-startup --offline-mode --python vie_anim_check.py -- \
      --blend ../CH_Vie_anim.blend --out <review dir>/anim_metrics.json [--step 1] [--only A02]

Every sampled frame of every production clip (names not starting with REST / EXP_) is posed through the
depsgraph and measured as the rig checks measure (vie_rig_render.surface_metrics):
  folded triangles (local rotation removed), volume ratio to REST, triangle area range, decal gap to the skin,
  rigid paw to torso clearance (< 0 = paw inside the body), panel gaps for A02,
plus the posed arm stretch (posed length / rest length) per side.
Read-only: the blend is never saved.
"""
import argparse
import importlib.util
import json
import os
import sys

import bpy

HERE = os.path.dirname(os.path.abspath(__file__))
ASSET_DIR = os.path.dirname(HERE)


def load_mod(name):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, name + ".py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


RR = load_mod("vie_rig_render")
SKIP = ("REST", "EXP_")


def log(*a):
    print("[vie_anim_check]", *a, flush=True)


def stretch(arm):
    out = {}
    for s in "LR":
        pb = arm.pose.bones["DEF-arm." + s]
        out[s] = (pb.tail - pb.head).length / pb.bone.length
    return out


def main(a):
    bpy.ops.wm.open_mainfile(filepath=os.path.abspath(a.blend), load_ui=False)
    arm = bpy.data.objects["CH_Vie_Rig"]
    RR.use_action(arm, "REST")
    rest = RR.surface_metrics(arm, None)
    if a.only:      # --only may also name EXP_ poses (KL-014E checks the fixed EXP_Giggling)
        clips = sorted(act.name for act in bpy.data.actions if act.name != "REST" and
                       any(act.name.startswith(o) for o in a.only.split(",")))
    else:
        clips = sorted(act.name for act in bpy.data.actions if not act.name.startswith(SKIP))
    res = {}
    for name in clips:
        act = bpy.data.actions[name]
        f0, f1 = int(act.frame_start), int(act.frame_end)
        frames = {}
        for f in sorted(set(range(f0, f1 + 1, a.step)) | {f1}):
            RR.use_action(arm, name, f)
            m = {k: v for k, v in RR.surface_metrics(arm, rest).items() if k not in RR.ARRAYS}
            m["stretch"] = stretch(arm)
            frames[f] = m
        s = RR.motion_summary(frames)
        s["stretch_max"] = {k: max(frames[g]["stretch"][k] for g in frames) for k in "LR"}
        s["stretch_frame"] = {k: max(frames, key=lambda g: frames[g]["stretch"][k]) for k in "LR"}
        s["decal_gap_min"] = min(min(v[0] for v in frames[g]["decal_gap"].values()) for g in frames)
        s["decal_gap_max"] = max(max(v[1] for v in frames[g]["decal_gap"].values()) for g in frames)
        for g in s["frames"]:
            s["frames"][g]["stretch"] = frames[int(g)]["stretch"]
        res[name] = s
        pc = " ".join("%s %s" % (k, "-" if v is None else "%+.3f" % v) for k, v in s["paw_clearance"].items())
        w = ""
        if "window" in s:
            ww = s["window"]
            w = " | panel gapL %+.4f..%+.4f torso %+.3f deepest %+.4f" % (
                ww["paw_gap_range"]["L"][0], ww["paw_gap_range"]["L"][1], ww["torso_clearance"], ww["deepest_inside"])
        log("%-27s folded %3d@%-3s vol %.3f..%.3f area %.2f..%.2f decal %+.4f..%+.4f paw-torso %s "
            "stretch L %.2f@%d R %.2f@%d%s" % (
                name, s["folded"], s["folded_frame"], s["volume_ratio_range"][0], s["volume_ratio_range"][1],
                s["tri_area_min"], s["tri_area_max"], s["decal_gap_min"], s["decal_gap_max"], pc,
                s["stretch_max"]["L"], s["stretch_frame"]["L"], s["stretch_max"]["R"], s["stretch_frame"]["R"], w))
    if a.out:
        os.makedirs(os.path.dirname(os.path.abspath(a.out)), exist_ok=True)
        data = {}
        if a.only and os.path.exists(a.out):
            with open(a.out, encoding="utf-8") as f:
                data = json.load(f)
        data.update(res)
        with open(a.out, "w", encoding="utf-8") as f:
            json.dump(data, f, indent=1)
        log("wrote", a.out)


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser()
    p.add_argument("--blend", default=os.path.join(ASSET_DIR, "CH_Vie_anim.blend"))
    p.add_argument("--out", default="")
    p.add_argument("--step", type=int, default=2)
    p.add_argument("--only", default="")
    main(p.parse_args(argv))
