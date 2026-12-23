"""KL-014B: export the Vie rig to GLB and check the export against Blender.

Headless:
  blender --background --factory-startup --offline-mode --python vie_rig_export.py -- \
      [--blend ../CH_Vie_rig.blend] [--out ../export/CH_Vie.glb] [--report <json>]

1. Opens CH_Vie_rig.blend (never the master) and samples the evaluated, world-space vertex positions
   of every mesh for a set of (action, frame) test points: armature skinning, the Copy Rotation
   constraints and the driven shape keys all evaluated by Blender.
2. Exports the rig meshes and the armature to one GLB: every action is sampled (constraints and
   drivers baked into joint TRS and morph weights), at most 4 joint influences per vertex.
3. Reads the GLB's JSON chunk: nodes, skin joints, morph target names, animations, joint weights.
4. Imports the GLB into an empty scene and evaluates the same test points from the imported
   animations; reports the per-vertex distance to Blender's own result.
Nothing is written next to the master; the .blend is opened read-only and never saved.
"""
import argparse
import json
import os
import re
import struct
import sys

import bpy
import numpy as np
from mathutils import kdtree

HERE = os.path.dirname(os.path.abspath(__file__))
ASSET_DIR = os.path.dirname(HERE)

TESTS = [("REST", 1), ("EXP_Happy", 1), ("EXP_Excited", 1), ("EXP_Sleeping", 1), ("EXP_Giggling", 1),
         ("POSE_Heart", 1), ("POSE_EyeRub", 1), ("POSE_WindowPull", 1), ("DEFORM_Squash", 1),
         ("DEFORM_Stretch", 1), ("DEFORM_Collapse", 1), ("MOTION_Wave", 30), ("MOTION_Blink", 18),
         ("MOTION_Gaze", 82), ("MOTION_Mouth", 60), ("MOTION_SquashStretch", 22)]


def log(*a):
    print("[vie_rig_export]", *a, flush=True)


def rig_meshes():
    return sorted([o for o in bpy.data.objects if o.type == "MESH" and o.name.startswith("CH_Vie_")
                   and any(m.type == "ARMATURE" for m in o.modifiers)], key=lambda o: o.name)


def world_coords_eval(ob):
    dg = bpy.context.evaluated_depsgraph_get()
    ev = ob.evaluated_get(dg)
    me = ev.to_mesh()
    P = np.empty(len(me.vertices) * 3, np.float64)
    me.vertices.foreach_get("co", P)
    P = P.reshape(-1, 3)
    M = np.array(ob.matrix_world)
    P = P @ M[:3, :3].T + M[:3, 3]
    ev.to_mesh_clear()
    return P


def set_action(ad, act, id_name=None):
    ad.action = act
    if hasattr(ad, "action_slot") and len(getattr(act, "slots", [])):
        slot = None
        if id_name is not None:
            slot = next((s for s in act.slots if s.name_display == id_name), None)
        ad.action_slot = slot or act.slots[0]


# ---------------------------------------------------------------- GLB JSON

def glb_json(path):
    data = open(path, "rb").read()
    L = struct.unpack("<I", data[12:16])[0]
    j = json.loads(data[20:20 + L])
    binc = data[20 + L + 8:]
    return j, binc


def accessor(j, binc, idx):
    a = j["accessors"][idx]
    bv = j["bufferViews"][a["bufferView"]]
    comp = {5126: np.float32, 5123: np.uint16, 5121: np.uint8, 5125: np.uint32}[a["componentType"]]
    n = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}[a["type"]]
    off = bv.get("byteOffset", 0) + a.get("byteOffset", 0)
    stride = bv.get("byteStride", 0)
    item = np.dtype(comp).itemsize * n
    if stride and stride != item:
        raw = np.frombuffer(binc, np.uint8, a["count"] * stride, off).reshape(-1, stride)[:, :item]
        arr = np.frombuffer(raw.tobytes(), comp).reshape(a["count"], n)
    else:
        arr = np.frombuffer(binc, comp, a["count"] * n, off).reshape(a["count"], n)
    if a.get("normalized") and comp != np.float32:
        arr = arr.astype(np.float64) / np.iinfo(comp).max
    return arr


def inspect_glb(path):
    j, binc = glb_json(path)
    rep = {"bytes": os.path.getsize(path)}
    rep["nodes"] = [n.get("name") for n in j["nodes"]]
    rep["skins"] = [{"joints": [j["nodes"][k]["name"] for k in s["joints"]]} for s in j.get("skins", [])]
    meshes = {}
    max_used = 0
    tris = 0
    for me in j["meshes"]:
        names = me.get("extras", {}).get("targetNames", [])
        prim_info = []
        for p in me["primitives"]:
            at = p["attributes"]
            nidx = j["accessors"][p["indices"]]["count"] if "indices" in p else j["accessors"][at["POSITION"]]["count"]
            tris += nidx // 3
            sets = sorted(k for k in at if k.startswith("JOINTS_"))
            used = 0
            wsum = (1.0, 1.0)
            if "WEIGHTS_0" in at:
                W = np.concatenate([accessor(j, binc, at["WEIGHTS_%s" % k[-1]]) for k in sets], axis=1)
                used = int((W > 1e-4).sum(axis=1).max())
                s = W.sum(axis=1)
                wsum = (round(float(s.min()), 4), round(float(s.max()), 4))
            max_used = max(max_used, used)
            prim_info.append({"verts": j["accessors"][at["POSITION"]]["count"], "joint_sets": len(sets),
                              "max_influences": used, "weight_sum": wsum,
                              "targets": len(p.get("targets", []))})
        meshes[me["name"]] = {"morphs": names, "primitives": prim_info}
    rep["meshes"] = meshes
    rep["triangles"] = tris
    rep["max_influences"] = max_used
    rep["materials"] = [m.get("name") for m in j.get("materials", [])]
    rep["images"] = [{"name": im.get("name"), "mime": im.get("mimeType"),
                      "bytes": j["bufferViews"][im["bufferView"]]["byteLength"] if "bufferView" in im else None}
                     for im in j.get("images", [])]
    anims = {}
    for a in j.get("animations", []):
        paths = {}
        tmax = 0.0
        for c in a["channels"]:
            paths[c["target"]["path"]] = paths.get(c["target"]["path"], 0) + 1
            smp = a["samplers"][c["sampler"]]
            tmax = max(tmax, float(j["accessors"][smp["input"]]["max"][0]))
        anims[a["name"]] = {"channels": paths, "seconds": round(tmax, 3)}
    rep["animations"] = anims
    rep["extensions_used"] = j.get("extensionsUsed", [])
    return rep


# ---------------------------------------------------------------- main

def main(a):
    blend = os.path.abspath(a.blend)
    out = os.path.abspath(a.out)
    if os.path.basename(blend) == "CH_Vie_master.blend":
        raise RuntimeError("export from the rig file, not the master")
    bpy.ops.wm.open_mainfile(filepath=blend, load_ui=False)
    scene = bpy.context.scene
    fps = scene.render.fps
    arm = bpy.data.objects["CH_Vie_Rig"]
    obs = rig_meshes()
    names = [o.name for o in obs]
    log("meshes", names)

    # 1. reference: Blender's own evaluation
    ref = {}
    rest = {o.name: world_coords_eval(o) for o in obs}
    for act_name, f in TESTS:
        act = bpy.data.actions[act_name]
        set_action(arm.animation_data, act)
        scene.frame_set(f)
        bpy.context.view_layer.update()
        ref[(act_name, f)] = {o.name: world_coords_eval(o) for o in obs}
        ref[(act_name, f, "start")] = int(act.frame_start)
    set_action(arm.animation_data, bpy.data.actions["REST"])
    scene.frame_set(1)

    # 2. export
    for o in bpy.data.objects:
        o.select_set(False)
    for o in obs + [arm]:
        o.hide_set(False)
        o.hide_viewport = False
        o.select_set(True)
    bpy.context.view_layer.objects.active = arm
    os.makedirs(os.path.dirname(out), exist_ok=True)
    if os.path.exists(out):
        os.remove(out)
    bpy.ops.export_scene.gltf(
        filepath=out, export_format="GLB", use_selection=True, export_apply=False,
        export_yup=True, export_texcoords=True, export_normals=True, export_tangents=False,
        export_materials="EXPORT", export_image_format="AUTO",
        export_skins=True, export_def_bones=False, export_influence_nb=4, export_all_influences=False,
        export_morph=True, export_morph_normal=True, export_morph_tangent=False,
        export_animations=True, export_animation_mode="ACTIONS", export_force_sampling=True,
        export_frame_step=1, export_anim_slide_to_zero=True, export_optimize_animation_size=True,
        export_extras=False, export_cameras=False, export_lights=False)
    log("exported", out, os.path.getsize(out), "bytes")

    # 3. what the file holds
    rep = inspect_glb(out)
    rep["blender"] = bpy.app.version_string
    rep["fps"] = fps

    # 4. round trip
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = fps
    bpy.ops.import_scene.gltf(filepath=out)
    scene = bpy.context.scene
    imp_arm = next(o for o in bpy.data.objects if o.type == "ARMATURE")
    # importer-created helpers (bone display shapes) carry no skin; ".001" suffixes come from name clashes
    imp = {re.sub(r"\.\d{3}$", "", o.name) if o.name not in names else o.name: o
           for o in bpy.data.objects if o.type == "MESH" and o.find_armature() is not None}
    rep["import"] = {"armature": imp_arm.name, "bones": [b.name for b in imp_arm.data.bones],
                     "meshes": {n: {"verts": len(o.data.vertices),
                                    "shape_keys": [k.name for k in o.data.shape_keys.key_blocks[1:]]
                                    if o.data.shape_keys else [],
                                    "max_groups": max(len(v.groups) for v in o.data.vertices)}
                                for n, o in imp.items()},
                     "actions": sorted(x.name for x in bpy.data.actions)}
    missing = [n for n in names if n not in imp]
    if missing:
        raise RuntimeError("meshes missing after import: %s (imported: %s)" % (missing, sorted(imp)))

    # rest-pose vertex correspondence (glTF splits vertices at seams; every split copy maps back)
    for ad_owner in [imp_arm] + [o.data.shape_keys for o in imp.values() if o.data.shape_keys]:
        if ad_owner.animation_data is None:
            ad_owner.animation_data_create()
    rest_act = next(x for x in bpy.data.actions if x.name.startswith("REST"))
    apply_imported(rest_act, imp_arm, imp)
    scene.frame_set(int(rest_act.frame_range[0]))
    corr = {}
    rest_err = 0.0
    for n, o in imp.items():
        P = world_coords_eval(o)
        kd = kdtree.KDTree(len(rest[n]))
        for i, p in enumerate(rest[n]):
            kd.insert(p, i)
        kd.balance()
        idx = np.empty(len(P), int)
        for i, p in enumerate(P):
            _, k, d = kd.find(p)
            idx[i] = k
            rest_err = max(rest_err, d)
        corr[n] = idx
    rep["rest_match_max_m"] = rest_err

    results = {}
    worst = 0.0
    for act_name, f in TESTS:
        cands = [x for x in bpy.data.actions if x.name == act_name or x.name.startswith(act_name + "_")
                 or x.name.startswith(act_name + ".")]
        act = next((x for x in cands if x.name == act_name), cands[0] if cands else None)
        if act is None:
            results["%s@%d" % (act_name, f)] = "missing"
            worst = float("inf")
            continue
        apply_imported(act, imp_arm, imp)
        fi = int(round(act.frame_range[0])) + (f - ref[(act_name, f, "start")])
        scene.frame_set(fi)
        bpy.context.view_layer.update()
        per = {}
        for n, o in imp.items():
            d = np.linalg.norm(world_coords_eval(o) - ref[(act_name, f)][n][corr[n]], axis=1)
            per[n] = {"max_mm": round(float(d.max()) * 1000, 3), "mean_mm": round(float(d.mean()) * 1000, 4)}
            worst = max(worst, float(d.max()))
        results["%s@%d" % (act_name, f)] = per
        log("%-24s frame %3d -> %3d  max %.3f mm" % (act_name, f, fi, max(v["max_mm"] for v in per.values())))
    rep["roundtrip"] = results
    rep["roundtrip_worst_mm"] = round(worst * 1000, 3)
    log("GLB %.1f KB, %d tris, max influences %d, %d animations, worst round-trip %.3f mm"
        % (rep["bytes"] / 1024, rep["triangles"], rep["max_influences"], len(rep["animations"]), worst * 1000))
    if a.report:
        os.makedirs(os.path.dirname(os.path.abspath(a.report)), exist_ok=True)
        with open(a.report, "w", encoding="utf-8") as fh:
            json.dump(rep, fh, indent=2, ensure_ascii=False)
        log("report", a.report)


def apply_imported(act, imp_arm, imp):
    """Assign one imported glTF animation to the armature and to every mesh's shape keys."""
    set_action(imp_arm.animation_data, act, imp_arm.name)
    for o in imp.values():
        sk = o.data.shape_keys
        if sk is None:
            continue
        slots = [s for s in getattr(act, "slots", []) if s.target_id_type == "KEY"]
        mine = [s for s in slots if s.name_display in (sk.name, o.name, o.data.name)]
        if mine:
            sk.animation_data.action = act
            sk.animation_data.action_slot = mine[0]
        else:
            # no morph channel for this mesh in this animation: weights stay at rest
            sk.animation_data.action = None
            for kb in sk.key_blocks[1:]:
                kb.value = 0.0


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser()
    p.add_argument("--blend", default=os.path.join(ASSET_DIR, "CH_Vie_rig.blend"))
    p.add_argument("--out", default=os.path.join(ASSET_DIR, "export", "CH_Vie.glb"))
    p.add_argument("--report", default="")
    main(p.parse_args(argv))
