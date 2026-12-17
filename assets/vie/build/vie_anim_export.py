"""KL-014D: export the core animation file to GLB and check it against Blender.

Headless:
  blender --background --factory-startup --offline-mode --python vie_anim_export.py -- \
      [--blend ../CH_Vie_anim.blend] [--out ../export/CH_Vie_anim.glb] [--report <json>]

Same export settings and round trip as vie_rig_export.py (KL-014B); only the test points change to
frames of the KL-014D clips. CH_Vie_anim.blend is opened read-only and never saved.
"""
import importlib.util
import os
import sys
import argparse

HERE = os.path.dirname(os.path.abspath(__file__))
ASSET_DIR = os.path.dirname(HERE)

spec = importlib.util.spec_from_file_location("vie_rig_export", os.path.join(HERE, "vie_rig_export.py"))
X = importlib.util.module_from_spec(spec)
spec.loader.exec_module(X)

X.TESTS = [("REST", 1), ("A01_WakeUp", 1), ("A01_WakeUp", 33), ("A01_WakeUp", 58), ("A01_WakeUp", 78),
           ("A02_NotificationPull_In", 8), ("A02_NotificationPull_In", 25), ("A02_NotificationPull_In", 32),
           ("A02_NotificationPull_In", 45), ("A02_NotificationPull_Hold", 16), ("A02_NotificationPull_Out", 18),
           ("A03_Celebration", 20), ("A04_Thinking_Hold", 1), ("A05_Depleted", 60), ("A06_Sleep_Breath", 30),
           ("A06_Wake", 7), ("A07_Idle_Look", 30), ("A07_Idle_Paw", 20), ("R01_ReadyToReview", 27),
           ("R01_ReadyToReview", 37),
           # KL-014E: Easter Eggs and interaction clips
           ("E01_Heart", 30), ("E02_SleepAccident", 79), ("E03_CuriousCursor", 62), ("E04_CatChase", 86),
           ("E05_DogChase", 58), ("E06_BirdChase", 135), ("E07_GhostTrick", 42), ("E08_StarPlay", 70),
           ("E09_ClickWave", 14), ("E10_Tickle", 12), ("E11_ShortFlight", 32), ("I01_DragStretch", 8),
           ("I02_ReleaseRebound", 4), ("I03_HeadPat", 8), ("EXP_Giggling", 1)]

if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser()
    p.add_argument("--blend", default=os.path.join(ASSET_DIR, "CH_Vie_anim.blend"))
    p.add_argument("--out", default=os.path.join(ASSET_DIR, "export", "CH_Vie_anim.glb"))
    p.add_argument("--report", default="")
    a = p.parse_args(argv)
    if os.path.basename(os.path.abspath(a.blend)) in ("CH_Vie_master.blend", "CH_Vie_rig.blend"):
        raise RuntimeError("export the animation file, not the master or the rig")
    X.main(a)
