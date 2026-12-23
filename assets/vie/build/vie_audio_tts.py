"""KL-014F voice generation (build-time only; nothing here ships in the app).

Runs inside an isolated venv outside the repo. Pipeline:
  1. reference clip: Kokoro-82M (Apache-2.0) English female voice `af_heart`
  2. lines:          Chatterbox Multilingual (MIT) cloned from that reference, TR + EN
  3. QC:             openai/whisper-small (MIT) round trip picks the best take

usage: python vie_audio_tts.py gen  <ref.wav> <out_dir> [takes]
       python vie_audio_tts.py gen  <ref.wav> <out_dir> <end_take> <start_take> flagged   (extra takes, only for unclean groups)
       python vie_audio_tts.py asr  <out_dir>   (only transcribes new takes)
"""
import os, sys, json, re
os.environ.setdefault("HF_HOME", os.path.join(os.environ.get("LOCALAPPDATA", os.path.expanduser("~/.cache")), "KlauvieDevTools", "vie-tts", "hf"))

LINES = {  # id: {lang: text}; *_noname = nickname-less alternative
    "A01": {"tr": "Hemen işe koyuluyorum, Boss!", "en": "Let's get to work, Boss!"},
    "A01_noname": {"tr": "Hemen işe koyuluyorum!", "en": "Let's get to work!"},
    "A02": {"tr": "Heyyy, sana bir soru varr!", "en": "Heyyy, there's a question for you!"},
    "A03": {"tr": "Yup yup, bittiii!", "en": "Yup yup, all doneee!"},
    "A04": {"tr": "Hmm... Bir onay gerekiyor.", "en": "Hmm... They need your approval."},
    "R01": {"tr": "Bir göz atar mısın, Boss?", "en": "Take a look, Boss?"},
    "R01_noname": {"tr": "Bir göz atar mısın?", "en": "Take a look?"},
}
# same voice, different expression intensity: (exaggeration, cfg_weight)
PERSONALITIES = {"calm": (0.35, 0.30), "balanced": (0.60, 0.25), "playful": (0.85, 0.15)}


def flagged(out):
    """groups whose best take is not clean yet: ASR similarity < 0.97, or a tail (much longer than the shortest good take)"""
    asr = json.load(open(f"{out}/asr.json", encoding="utf-8"))
    groups = {}
    for f, r in asr.items():
        groups.setdefault(f.rsplit("__", 1)[0], []).append(r)
    bad = set()
    for g, rs in groups.items():
        top = max(r["sim"] for r in rs)
        ok = [r for r in rs if r["sim"] >= top - 0.03]
        pick = min(ok, key=lambda r: r["dur"])
        shortest = min(r["dur"] for r in rs if r["sim"] >= 0.85) if any(r["sim"] >= 0.85 for r in rs) else pick["dur"]
        if top < 0.97 or pick["dur"] > 1.4 * shortest or pick["dur"] > 3.0:
            bad.add(g)
    return bad


def gen(ref, out, takes, start=0, only_flagged=False):
    import torch, soundfile as sf
    from chatterbox.mtl_tts import ChatterboxMultilingualTTS
    m = ChatterboxMultilingualTTS.from_pretrained(device="cuda")
    os.makedirs(out, exist_ok=True)
    bad = flagged(out) if only_flagged else None
    for lid, d in LINES.items():
        for lang, text in d.items():
            for pers, (ex, cfg) in PERSONALITIES.items():
                if bad is not None and f"{lid}__{lang}__{pers}" not in bad:
                    continue
                for k in range(start, takes):
                    f = f"{out}/{lid}__{lang}__{pers}__{k}.wav"
                    if os.path.exists(f):
                        continue
                    torch.manual_seed(1400 + k)
                    w = m.generate(text, language_id=lang, audio_prompt_path=ref, exaggeration=ex, cfg_weight=cfg)
                    sf.write(f, w.squeeze().cpu().numpy(), m.sr)
                    print("wrote", f, flush=True)


def norm(s):
    """lower-case, drop punctuation, squeeze stretched letters (Heyyy -> hey) so the playful elongations do not count as errors"""
    s = s.replace("İ", "i").replace("I", "ı").lower()
    return [re.sub(r"(.)\1+", r"\1", w) for w in re.sub(r"[^a-zçğıöşü0-9 ]", "", s).split()]


def similarity(ref, hyp):
    import difflib
    return round(difflib.SequenceMatcher(None, " ".join(norm(ref)), " ".join(norm(hyp))).ratio(), 3)


def asr(out):
    import torch, soundfile as sf, numpy as np, difflib
    from transformers import pipeline
    import torchaudio
    pipe = pipeline("automatic-speech-recognition", model="openai/whisper-small", device=0, torch_dtype=torch.float16)
    res = json.load(open(f"{out}/asr.json", encoding="utf-8")) if os.path.exists(f"{out}/asr.json") else {}
    for f in sorted(x for x in os.listdir(out) if x.endswith(".wav")):
        if f in res:
            continue
        lid, lang, pers, k = f[:-4].split("__")
        a, sr = sf.read(f"{out}/{f}")
        a16 = torchaudio.functional.resample(torch.tensor(a, dtype=torch.float32), sr, 16000).numpy()
        txt = pipe({"raw": a16, "sampling_rate": 16000}, generate_kwargs={"language": "turkish" if lang == "tr" else "english", "task": "transcribe"})["text"]
        ref = LINES[lid][lang]
        res[f] = {"asr": txt.strip(), "sim": similarity(ref, txt), "dur": round(len(a) / sr, 2), "peak": round(float(np.abs(a).max()), 3)}
        print(f, res[f], flush=True)
    json.dump(res, open(f"{out}/asr.json", "w", encoding="utf-8"), ensure_ascii=False, indent=1)


def resim(out):
    """recompute similarities from the stored transcripts (after changing norm())"""
    res = json.load(open(f"{out}/asr.json", encoding="utf-8"))
    for f, r in res.items():
        lid, lang, _, _ = f[:-4].split("__")
        r["sim"] = similarity(LINES[lid][lang], r["asr"])
    json.dump(res, open(f"{out}/asr.json", "w", encoding="utf-8"), ensure_ascii=False, indent=1)


if __name__ == "__main__":
    if sys.argv[1] == "gen":
        gen(sys.argv[2], sys.argv[3], int(sys.argv[4]) if len(sys.argv) > 4 else 3,
            int(sys.argv[5]) if len(sys.argv) > 5 else 0, len(sys.argv) > 6 and sys.argv[6] == "flagged")
    elif sys.argv[1] == "resim":
        resim(sys.argv[2])
    else:
        asr(sys.argv[2])
