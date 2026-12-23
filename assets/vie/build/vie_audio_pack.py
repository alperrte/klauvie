"""KL-014F packer + review mixer (build-time only).

Takes the raw TTS takes (best take per line chosen by an ASR round trip) and the procedural SFX WAVs,
and produces
  assets/vie/audio/voice/<lang>/<id>_<personality>.ogg   Opus, mono, 24 kHz source
  assets/vie/audio/sfx/<name>.ogg                        Opus, mono
  assets/vie/audio/audio_manifest.json                   inventory + measured loudness + fit to the animation cues
  assets/vie/audio/mouth_envelopes.json                  30 fps mouth-open envelopes (simple mouth match, no phonemes)
and the review files (mp3 / mp4 with audio) from assets/vie/audio/cue_map.json + the animation manifests.

Run inside the TTS venv (needs numpy, scipy, soundfile, pyloudnorm):
  python vie_audio_pack.py --takes <dir> --sfx <dir> --ffmpeg <ffmpeg.exe> [--review <dir>] [--skip-review]
"""
import os, sys, json, argparse, subprocess, shutil
import numpy as np, soundfile as sf, pyloudnorm as pyln
from scipy.signal import butter, sosfiltfilt, resample_poly

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
AUD = os.path.join(ROOT, "assets", "vie", "audio")
MAN = os.path.join(ROOT, "assets", "vie", "anim", "manifests")
REV_ANIM = os.path.join(ROOT, "design", "vie-3d", "review", "animations")
SR = 44100
VOICE_LUFS = -18.0
PERS = ["calm", "balanced", "playful"]
LINE_IDS = ["A01", "A01_noname", "A02", "A03", "A04", "R01", "R01_noname"]
LANGS = ["tr", "en"]


def run(*a):
    subprocess.run([str(x) for x in a], check=True)


def lufs(x, sr):
    y = np.concatenate([x, np.zeros(max(0, int(0.6 * sr) - len(x)))])
    return float(pyln.Meter(sr).integrated_loudness(y))


def peak_db(x):
    return float(20 * np.log10(np.max(np.abs(x)) + 1e-9))


def soft_ceiling(x, ceil_db):
    c = 10 ** (ceil_db / 20)
    return np.tanh(x / c) * c if np.max(np.abs(x)) > c else x


# ---------------------------------------------------------------- voice processing
SFX_LIFT_DB = 6.0


def cap_pauses(x, sr, max_gap_s, floor_db=-42.0):
    """Shorten internal silences longer than max_gap_s (model hesitations) with 15 ms cross-fades; the first/last sample are untouched."""
    hop = int(0.01 * sr)
    env = 20 * np.log10(np.sqrt(np.convolve(x ** 2, np.ones(hop) / hop, "same")) + 1e-9)
    quiet = env < env.max() + floor_db
    out, i, n, xf = [], 0, len(x), int(0.015 * sr)
    keep_max = int(max_gap_s * sr)
    while i < n:
        if not quiet[i]:
            j = i
            while j < n and not quiet[j]: j += 1
            out.append(x[i:j]); i = j
        else:
            j = i
            while j < n and quiet[j]: j += 1
            seg = x[i:j]
            if len(seg) > keep_max and i > 0 and j < n:
                h = keep_max // 2
                head, tail = seg[:h].copy(), seg[-h:].copy()
                head[-xf:] *= np.linspace(1, 0, xf); tail[:xf] *= np.linspace(0, 1, xf)
                seg = np.concatenate([head, tail])
            out.append(seg); i = j
    return np.concatenate(out)


def process_voice(x, sr):
    x = x - np.mean(x)
    x = sosfiltfilt(butter(2, 70, "highpass", fs=sr, output="sos"), x)
    x = sosfiltfilt(butter(4, 9500, "lowpass", fs=sr, output="sos"), x)   # no harsh top end
    hop = int(0.01 * sr)
    env = 20 * np.log10(np.sqrt(np.convolve(x ** 2, np.ones(hop) / hop, "same")) + 1e-9)
    pk = env.max()
    idx = np.where(env > pk - 38)[0]
    a = max(0, idx[0] - int(0.03 * sr)); b = min(len(x), idx[-1] + int(0.07 * sr))
    x = x[a:b].copy()
    x = cap_pauses(x, sr, 0.40)
    fi, fo = int(0.008 * sr), int(0.045 * sr)
    x[:fi] *= np.linspace(0, 1, fi) ** 2
    x[-fo:] *= np.linspace(1, 0, fo) ** 2
    g = VOICE_LUFS - lufs(x, sr)
    x = x * 10 ** (g / 20)
    return soft_ceiling(x, -1.5)


def mouth_envelope(x, sr, fps=30):
    win = int(sr / fps)
    n = int(len(x) / sr * fps) + 1
    e = np.array([np.sqrt(np.mean(x[max(0, int(i * sr / fps) - win // 2): int(i * sr / fps) + win // 2 + 1] ** 2) + 1e-12) for i in range(n)])
    e = e / (np.percentile(e, 95) + 1e-9)
    o = np.zeros(n); s = 0.0
    for i, v in enumerate(e):                       # fast attack, slower release: reads as an open/close
        s = s + (v - s) * (0.7 if v > s else 0.35)
        o[i] = s
    o = np.clip(o, 0, 1.0) ** 0.8
    o[o < 0.08] = 0
    return [round(float(v), 2) for v in o]


KEY = {("A01", "tr"): "koyuluyorum", ("A02", "tr"): "soru", ("A02", "en"): "question", ("A04", "tr"): "onay", ("A04", "en"): "approval",
       ("R01", "tr"): "atar", ("R01", "en"): "look"}   # the one content word that must be heard


def pick_takes(takes_dir):
    asr = json.load(open(os.path.join(takes_dir, "asr.json"), encoding="utf-8"))
    best, report = {}, {}
    for lid in LINE_IDS:
        for lang in LANGS:
            for p in PERS:
                c = [(f"{lid}__{lang}__{p}__{k}.wav") for k in range(9)]
                c = [f for f in c if f in asr]
                top = max(asr[f]["sim"] for f in c)
                ok = [f for f in c if asr[f]["sim"] >= top - 0.03 and asr[f]["peak"] < 0.985]
                key = KEY.get((lid.replace("_noname", ""), lang))
                ok = [f for f in ok if not key or key in asr[f]["asr"].lower()] or ok
                f = min(ok or c, key=lambda f: asr[f]["dur"])   # right words first, then the tightest take (no tails)
                best[(lid, lang, p)] = f
                report[f"{lid}/{lang}/{p}"] = {"take": f, "asr": asr[f]["asr"], "sim": asr[f]["sim"]}
    return best, report


# ---------------------------------------------------------------- encode
def opus(ffmpeg, wav, out, kbps):
    os.makedirs(os.path.dirname(out), exist_ok=True)
    run(ffmpeg, "-y", "-loglevel", "error", "-i", wav, "-ac", "1", "-c:a", "libopus", "-b:a", f"{kbps}k", "-vbr", "on", "-application", "audio", "-compression_level", "10", out)


def decode(ffmpeg, f, sr):
    tmp = f + ".tmp.wav"
    run(ffmpeg, "-y", "-loglevel", "error", "-i", f, "-ac", "1", "-ar", sr, tmp)
    x, _ = sf.read(tmp); os.remove(tmp)
    return x


# ---------------------------------------------------------------- mixer
class Bank:
    def __init__(self, voice_wavs, sfx_dir, cue_map):
        self.voice_wavs, self.sfx_dir, self.cm = voice_wavs, sfx_dir, cue_map
        self.cache = {}

    def sfx(self, name):
        if name not in self.cache:
            x, sr = sf.read(os.path.join(self.sfx_dir, name + ".wav"))
            self.cache[name] = x if sr == SR else resample_poly(x, SR, sr)
        return self.cache[name]

    def voice(self, lid, lang, pers, nickname):
        if lid == "A05":
            return self.sfx("pffff")
        key = (lid if nickname or lid not in ("A01", "R01") else lid + "_noname", lang, pers)
        if key not in self.cache:
            x, sr = sf.read(self.voice_wavs[key])
            self.cache[key] = resample_poly(x, SR * 1, sr) if sr == SR else resample_poly(x, 147, 80) if sr == 24000 else x
        return self.cache[key]


def manifest(name):
    return json.load(open(os.path.join(MAN, name + ".json"), encoding="utf-8"))


def cue_time(man, cue, nth=1):
    cs = [c for c in (man.get("cues") or man.get("sound_cues") or []) if c["cue"] == cue]
    return cs[nth - 1]["time_s"] if len(cs) >= nth else None


def render_timeline(bank, segments, total_s, lang="tr", pers="balanced", voice_on=True, nickname=True, stats=None):
    """segments: [(clip_name, start_s)]. Returns mono float array of total_s seconds."""
    n = int(total_s * SR)
    vtrack, stracks = np.zeros(n), []
    duck_db = bank.cm["voice_ducking"]["default_duck_db"]
    vint = []
    events = []
    for clip, t0 in segments:
        spec = bank.cm["clips"].get(clip)
        if not spec:
            continue
        man = manifest(clip)
        for ev in spec["events"]:
            t = ev["at_s"] if "at_s" in ev else cue_time(man, ev["cue"], ev.get("nth", 1))
            if t is None:
                raise SystemExit(f"cue {ev} not in {clip}")
            events.append((t0 + t + ev.get("offset_s", 0.0), ev, clip))
    for t, ev, clip in sorted(events, key=lambda e: e[0]):
        if "voice" in ev:
            if not voice_on:
                continue
            x = bank.voice(ev["voice"], lang, pers, nickname)
            i = int(t * SR); j = min(n, i + len(x))
            vtrack[i:j] += x[: j - i] * 10 ** (ev.get("gain_db", 0) / 20)
            vint.append((t, t + len(x) / SR))
            if stats is not None:
                stats.append({"clip": clip, "line": ev["voice"], "start_s": round(t, 3), "end_s": round(t + len(x) / SR, 3)})
        else:
            if ev.get("when") == "voice_off" and voice_on:
                continue
            x = bank.sfx(ev["sound"]) * 10 ** (ev.get("gain_db", 0) / 20)
            tr = np.zeros(n); i = int(t * SR); j = min(n, i + len(x))
            if i < n:
                tr[i:j] = x[: j - i]
            stracks.append((tr, ev.get("duck_db", duck_db)))
    duck = np.ones(n)
    for a, b in vint:
        duck[int(a * SR): int(b * SR)] = 0
    k = np.ones(1)
    # smooth: 20 ms attack, 150 ms release (asymmetric one-pole)
    ga, gr = np.exp(-1 / (0.02 * SR)), np.exp(-1 / (0.15 * SR))
    env = np.empty(n); s = 1.0
    for i in range(n):
        tgt = duck[i]; c = ga if tgt < s else gr
        s = tgt + (s - tgt) * c
        env[i] = s
    out = vtrack.copy()
    for tr, dd in stracks:
        out += tr * (1 + (10 ** (dd / 20) - 1) * (1 - env))
    return soft_ceiling(out, -1.0)


def write_mp3(ffmpeg, x, out, kbps=160):
    tmp = out + ".tmp.wav"
    sf.write(tmp, x, SR, subtype="PCM_16")
    run(ffmpeg, "-y", "-loglevel", "error", "-i", tmp, "-c:a", "libmp3lame", "-b:a", f"{kbps}k", "-ac", "2", out)
    os.remove(tmp)


def probe_dur(ffmpeg, f):
    ff = ffmpeg.replace("ffmpeg.exe", "ffprobe.exe")
    r = subprocess.run([ff, "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", f], capture_output=True, text=True, check=True)
    return float(r.stdout.strip())


def chain(names):
    t, out = 0.0, []
    for nme in names:
        out.append((nme, t)); t += manifest(nme)["frames"] / 30
    return out


CORE_VIDEOS = [("A01_WakeUp", ["A01_WakeUp"]), ("A02_NotificationPull", ["A02_NotificationPull_In", "A02_NotificationPull_Hold", "A02_NotificationPull_Out"]),
               ("A03_Celebration", ["A03_Celebration"]), ("A04_Thinking", ["A04_Thinking_In", "A04_Thinking_Hold", "A04_Thinking_Out"]),
               ("A05_Depleted", ["A05_Depleted"]), ("A06_Sleep_Wake", ["A06_Sleep_In", "A06_Sleep_Breath", "A06_Wake"]),
               ("A07_CalmIdle", []), ("R01_ReadyToReview", ["R01_ReadyToReview"])]
EGG_VIDEOS = [(e, [e]) for e in ["E01_Heart", "E02_SleepAccident", "E03_CuriousCursor", "E04_CatChase", "E05_DogChase", "E06_BirdChase",
                                 "E07_GhostTrick", "E08_StarPlay", "E09_ClickWave", "E10_Tickle", "E11_ShortFlight"]]
# Vie_interactions.mp4 layout (frames): I01 8+18 hold, I02 24+8, I03 40+8, Sleep_Breath 45, Wake 30+6
INTER_SEG = [("I01_DragStretch", 0.0), ("I02_ReleaseRebound", 26 / 30), ("I03_HeadPat", 58 / 30)]


def video_audio(ffmpeg, bank, folder, items, **kw):
    """Per-file audio + the concatenated audio of the compilation."""
    parts, files = [], []
    for name, clips in items:
        f = os.path.join(folder, name + ".mp4"); d = probe_dur(ffmpeg, f)
        segs = chain(clips) if clips else []
        parts.append(render_timeline(bank, segs, d, **kw)); files.append((name, f, d))
    return files, parts


def mux(ffmpeg, video, audio_wav, out, ):
    run(ffmpeg, "-y", "-loglevel", "error", "-i", video, "-i", audio_wav, "-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy", "-c:a", "aac", "-b:a", "160k", "-ac", "2", "-shortest", out)


def concat_video(ffmpeg, files, out, scale=None):
    if scale is None:
        lst = out + ".txt"
        open(lst, "w", encoding="utf-8").write("".join("file '%s'\n" % f.replace("\\", "/") for f in files))
        run(ffmpeg, "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", lst, "-c", "copy", out); os.remove(lst)
        return
    w, h = scale
    args, fl = [], []
    for i, f in enumerate(files):
        args += ["-i", f]
        fl.append(f"[{i}:v]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=0xf2f1f4,setsar=1,fps=30[v{i}]")
    cat = "".join(f"[v{i}]" for i in range(len(files))) + f"concat=n={len(files)}:v=1:a=0[v]"
    run(ffmpeg, "-y", "-loglevel", "error", *args, "-filter_complex", ";".join(fl + [cat]), "-map", "[v]", "-c:v", "libx264", "-crf", "18", "-pix_fmt", "yuv420p", out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--takes", required=True); ap.add_argument("--sfx", required=True); ap.add_argument("--ffmpeg", required=True)
    ap.add_argument("--work", required=True, help="scratch dir for processed WAVs")
    ap.add_argument("--review", default=os.path.join(ROOT, "design", "vie-3d", "review", "audio"))
    ap.add_argument("--skip-review", action="store_true")
    a = ap.parse_args()
    ff = a.ffmpeg
    cm = json.load(open(os.path.join(AUD, "cue_map.json"), encoding="utf-8"))
    best, picks = pick_takes(a.takes)

    # 1. voice: process + encode + measure
    vwav, inv, mouth = {}, [], {}
    for (lid, lang, p), f in sorted(best.items()):
        x, sr = sf.read(os.path.join(a.takes, f))
        y = process_voice(x, sr)
        w = os.path.join(a.work, "voice", lang, f"{lid}_{p}.wav"); os.makedirs(os.path.dirname(w), exist_ok=True)
        sf.write(w, y, sr, subtype="PCM_16"); vwav[(lid, lang, p)] = w
        out = os.path.join(AUD, "voice", lang, f"{lid}_{p}.ogg"); opus(ff, w, out, 28)
        d = decode(ff, out, "24000")
        base = lid.replace("_noname", ""); line = cm["lines"][base]
        text = line.get(lang + "_noname") if lid.endswith("_noname") else line[lang]
        inv.append({"id": lid, "kind": "voice", "lang": lang, "personality": p, "file": f"voice/{lang}/{lid}_{p}.ogg", "text": text,
                    "nickname_variant": "none" if lid.endswith("_noname") else ("{nickname}" if "{nickname}" in line[lang] else "n/a"),
                    "duration_s": round(len(y) / sr, 3), "lufs": round(lufs(d, 24000), 1), "peak_db": round(peak_db(d), 1),
                    "bytes": os.path.getsize(out), "source": "Chatterbox Multilingual (MIT), reference: Kokoro-82M af_heart (Apache-2.0)",
                    "take": picks[f"{lid}/{lang}/{p}"]["take"], "asr_check": picks[f"{lid}/{lang}/{p}"]["asr"], "asr_similarity": picks[f"{lid}/{lang}/{p}"]["sim"]})
        mouth[f"{lang}/{lid}_{p}"] = mouth_envelope(y, sr)

    # 2. sfx: encode + measure
    # one uniform lift keeps the relative balance of the synthesized set; the loudest peak (pffff, -9.5 dB) lands at -3.5 dB
    sfx_dir = os.path.join(a.work, "sfx_lifted"); os.makedirs(sfx_dir, exist_ok=True)
    for fn in os.listdir(a.sfx):
        if fn.endswith(".wav"):
            x, sr = sf.read(os.path.join(a.sfx, fn)); sf.write(os.path.join(sfx_dir, fn), x * 10 ** (SFX_LIFT_DB / 20), sr, subtype="PCM_16")
    for fn in sorted(os.listdir(sfx_dir)):
        if not fn.endswith(".wav"):
            continue
        name = fn[:-4]; x, sr = sf.read(os.path.join(sfx_dir, fn))
        sub = "voice" if name == "pffff" else "sfx"
        rel = "voice/A05_pffff.ogg" if name == "pffff" else f"sfx/{name}.ogg"
        out = os.path.join(AUD, rel); opus(ff, os.path.join(sfx_dir, fn), out, 40)
        d = decode(ff, out, str(sr))
        inv.append({"id": "A05" if name == "pffff" else name, "kind": "voice" if name == "pffff" else "sfx", "lang": "any" if name == "pffff" else None,
                    "file": rel, "duration_s": round(len(x) / sr, 3), "lufs": round(lufs(d, sr), 1), "peak_db": round(peak_db(d), 1),
                    "bytes": os.path.getsize(out), "source": "procedural synthesis (assets/vie/build/vie_audio_sfx.py; numpy+scipy, no samples, no models)"})
        if name == "pffff":
            mouth["any/A05_pffff"] = mouth_envelope(x, sr)

    # 3. fit of each voice line to its animation clip
    fit = []
    for lid, line in cm["lines"].items():
        man = manifest(line["clip"]); cue = cue_time(man, "voice"); clip_len = man["frames"] / 30
        for e in inv:
            if e["kind"] == "voice" and e["id"].replace("_noname", "") == lid and e["personality" if "personality" in e else "id"] and (e.get("lang") in LANGS):
                pass
        durs = {(e["lang"], e["personality"], e["id"]): e["duration_s"] for e in inv if e["kind"] == "voice" and e.get("personality") and e["id"].replace("_noname", "") == lid}
        for (lang, p, vid), d in sorted(durs.items()):
            if p == "balanced" and not vid.endswith("noname"):
                fit.append({"line": lid, "lang": lang, "clip": line["clip"], "voice_cue_s": cue, "voice_ends_s": round(cue + d, 2), "clip_len_s": round(clip_len, 2),
                            "spills_past_clip_s": round(max(0.0, cue + d - clip_len), 2)})
        if lid == "A05":
            d = [e["duration_s"] for e in inv if e["id"] == "A05"][0]
            fit.append({"line": lid, "lang": "any", "clip": line["clip"], "voice_cue_s": cue, "voice_ends_s": round(cue + d, 2), "clip_len_s": round(clip_len, 2), "spills_past_clip_s": round(max(0.0, cue + d - clip_len), 2)})

    total = sum(e["bytes"] for e in inv)
    audio_manifest = {"_doc": "Sound inventory of Vie (KL-014F). Cue placement: cue_map.json. Voice is never the only carrier of information (VIE_ANIMATIONS.md §6).",
                      "format": {"voice": "Ogg Opus mono, 28 kbps, 24 kHz source, ~-18 LUFS integrated", "sfx": "Ogg Opus mono, 40 kbps, 44.1 kHz source, +6 dB uniform lift over the raw synth (peaks <= -3.5 dB)"},
                      "personalities": {"calm": {"exaggeration": 0.35, "cfg_weight": 0.30}, "balanced": {"exaggeration": 0.60, "cfg_weight": 0.25}, "playful": {"exaggeration": 0.85, "cfg_weight": 0.15}},
                      "total_bytes": total, "budget_bytes": 5_000_000, "files": len(inv), "assets": inv, "voice_fit_to_clip": fit}
    json.dump(audio_manifest, open(os.path.join(AUD, "audio_manifest.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    json.dump({"fps": 30, "note": "mouth-open amount 0..1 per frame, from the signal energy. Simple open/close, not phonemes. Runtime may drive the Open morph with it.", "envelopes": mouth},
              open(os.path.join(AUD, "mouth_envelopes.json"), "w"), separators=(",", ":"))
    print("assets", len(inv), "bytes", total, "(+ mouth json %d)" % os.path.getsize(os.path.join(AUD, "mouth_envelopes.json")))

    if a.skip_review:
        return
    # 4. review files
    R = a.review; os.makedirs(R, exist_ok=True)
    bank = Bank(vwav, sfx_dir, cm)
    def seqmix(lines, lang, p, gap=0.7):
        out = [np.zeros(int(0.3 * SR))]
        for lid in lines:
            out += [bank.voice(lid, lang, p, True), np.zeros(int(gap * SR))]
        return np.concatenate(out)
    for lang in LANGS:
        write_mp3(ff, seqmix(LINE_IDS[:5] + ["A05"] + LINE_IDS[5:], lang, "balanced"), os.path.join(R, f"Vie_voice_{lang.upper()}.mp3"))
    pers_parts = [np.zeros(int(0.3 * SR))]
    for lang in LANGS:
        for p in PERS:
            pers_parts += [bank.voice("A02", lang, p, True), np.zeros(int(1.0 * SR))]
        pers_parts += [np.zeros(int(0.8 * SR))]
    write_mp3(ff, np.concatenate(pers_parts), os.path.join(R, "Vie_voice_personalities.mp3"))
    order = ["rub", "yawn", "whoosh_short", "whoosh_long", "jelly_stretch", "jelly_pop", "boing", "panel_slide", "panel_settle", "think_hum", "chime_review",
             "stars_sparkle", "soft_land", "sigh", "heart_pop", "heart_pulse", "heart_fade", "giggle_a", "giggle_b", "giggle_c", "startle", "vanish", "appear",
             "tada_small", "star_appear", "catch_star", "pat_happy", "meow_a", "meow_b", "bark_single", "bark_double", "chirp_a", "chirp_b", "chirp_c", "window_close", "pffff"]
    t, idx, parts = 0.3, [], [np.zeros(int(0.3 * SR))]
    for nme in order:
        x = bank.sfx(nme); idx.append(f"{t:6.2f}s  {nme}"); parts += [x, np.zeros(int(0.5 * SR))]; t += len(x) / SR + 0.5
    write_mp3(ff, np.concatenate(parts), os.path.join(R, "Vie_sfx_all.mp3"))
    open(os.path.join(R, "Vie_sfx_all_index.txt"), "w", encoding="utf-8").write("\n".join(idx) + "\n")

    kw = dict(lang="tr", pers="balanced", voice_on=True, nickname=True)
    core_dir, egg_dir = os.path.join(REV_ANIM, "core"), os.path.join(REV_ANIM, "easter-eggs")
    files, parts = video_audio(ff, bank, core_dir, CORE_VIDEOS, **kw)
    # A02 signature: separate audio + video
    i = [n for n, _, _ in files].index("A02_NotificationPull")
    write_mp3(ff, parts[i], os.path.join(R, "Vie_A02_signature_audio.mp3"))
    tmpw = os.path.join(a.work, "a02.wav"); sf.write(tmpw, parts[i], SR); mux(ff, files[i][1], tmpw, os.path.join(R, "Vie_A02_signature_with_audio.mp4"))
    wav = os.path.join(a.work, "core.wav"); sf.write(wav, np.concatenate(parts), SR)
    cv = os.path.join(a.work, "core_video.mp4"); concat_video(ff, [f for _, f, _ in files], cv, scale=(1280, 720))
    mux(ff, cv, wav, os.path.join(R, "Vie_core_with_audio.mp4"))
    # eggs + interactions
    files, parts = video_audio(ff, bank, egg_dir, EGG_VIDEOS, **kw)
    inter = os.path.join(egg_dir, "Vie_interactions.mp4"); d = probe_dur(ff, inter)
    parts.append(render_timeline(bank, INTER_SEG, d, **kw))
    wav = os.path.join(a.work, "eggs.wav"); sf.write(wav, np.concatenate(parts), SR)
    ev = os.path.join(a.work, "eggs_video.mp4"); concat_video(ff, [f for _, f, _ in files] + [inter], ev)
    mux(ff, ev, wav, os.path.join(R, "Vie_eggs_with_audio.mp4"))
    # english variants of the core film for the TR/EN comparison
    files, parts = video_audio(ff, bank, core_dir, CORE_VIDEOS, **dict(kw, lang="en"))
    wav = os.path.join(a.work, "core_en.wav"); sf.write(wav, np.concatenate(parts), SR)
    mux(ff, cv, wav, os.path.join(R, "Vie_core_with_audio_EN.mp4"))
    print("review done ->", R)


if __name__ == "__main__":
    main()
