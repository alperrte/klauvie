"""Vie sound effects: original procedural synthesis (numpy + scipy), no samples, no models, no network.

    python vie_audio_sfx.py --out <dir for 44.1 kHz mono 16-bit wavs>

Every sound is built from oscillators, filtered noise and formant filters written here, so the output has no
third-party licence attached (see assets/vie/audio/AUDIO.md). Levels are normalised per sound to a common
RMS over its active part with a soft limiter; the encoder step (vie_audio_pack.py) only converts.
Design rules: nothing above ~9 kHz, no hard onsets (5 ms fade in), no clipping, short natural tails.
"""
import argparse
import os
import wave

import numpy as np
from scipy import signal

SR = 44100
RNG = np.random.default_rng(14)  # fixed seed: the build is reproducible


# ---------- building blocks ----------
def t_axis(dur):
    return np.arange(int(dur * SR)) / SR


def osc(freq, shape="sine"):
    """Oscillator from a per-sample frequency array (phase accumulation, so glides are click free)."""
    ph = 2 * np.pi * np.cumsum(freq) / SR
    if shape == "sine":
        return np.sin(ph)
    if shape == "saw":  # band-limited enough once low-passed; used as a glottal-like source
        return 2 * ((ph / (2 * np.pi)) % 1.0) - 1
    raise ValueError(shape)


def glide(points, n):
    """Piecewise-linear contour through (position 0..1, value) points."""
    xs, ys = zip(*points)
    return np.interp(np.linspace(0, 1, n), xs, ys)


def noise(n):
    return RNG.standard_normal(n)


def sos_filter(x, kind, freq, order=2):
    return signal.sosfilt(signal.butter(order, freq, btype=kind, fs=SR, output="sos"), x)


def bandpass(x, lo, hi, order=2):
    return sos_filter(x, "bandpass", [lo, hi], order)


def formants(src, fmts):
    """Parallel resonators: a cheap, soft vowel filter. fmts = [(freq, bandwidth, gain)]."""
    out = np.zeros_like(src)
    for f, bw, g in fmts:
        out += g * bandpass(src, max(f - bw / 2, 60), min(f + bw / 2, SR / 2 - 100), 2)
    return out


def exp_env(n, attack=0.01, decay=0.2):
    t = np.arange(n) / SR
    a = np.clip(t / max(attack, 1e-4), 0, 1)
    return a * np.exp(-t / decay)


def swell(n, attack=0.3, release=0.4):
    """Smooth rise / fall (raised cosine) for breath and hum sounds."""
    a = int(n * attack)
    r = int(n * release)
    e = np.ones(n)
    e[:a] = 0.5 - 0.5 * np.cos(np.pi * np.arange(a) / max(a, 1))
    e[n - r:] = 0.5 + 0.5 * np.cos(np.pi * np.arange(r) / max(r, 1))
    return e


def vibrato(n, rate, depth, start=0.0):
    t = np.arange(n) / SR
    return 1 + depth * np.sin(2 * np.pi * rate * t) * np.clip((t - start) / 0.1, 0, 1)


def bell(freq, dur, decay=0.18, partials=((1, 1.0), (2.76, 0.35), (5.4, 0.12))):
    t = t_axis(dur)
    y = sum(a * np.sin(2 * np.pi * freq * r * t) * np.exp(-t / (decay / (1 + 0.6 * (r - 1)))) for r, a in partials)
    return y * np.clip(t / 0.004, 0, 1)


def place(buf, x, at, gain=1.0):
    i = int(at * SR)
    end = min(len(buf), i + len(x))
    if end > i:
        buf[i:end] += x[: end - i] * gain


def blank(dur):
    return np.zeros(int(dur * SR))


def finish(x, target_rms_db=-23.0, peak_db=-3.0, fade_in=0.005, fade_out=0.02, lp=9000):
    """Low-pass, fade, trim silence, level by RMS of the active part, soft-limit under the peak ceiling."""
    x = sos_filter(x, "lowpass", lp, 2)
    x = x - np.mean(x)
    act = np.abs(x) > 0.02 * np.max(np.abs(x))
    idx = np.where(act)[0]
    if len(idx):
        x = x[max(idx[0] - int(0.01 * SR), 0): min(idx[-1] + int(0.06 * SR), len(x))]
    n = len(x)
    fi, fo = int(fade_in * SR), min(int(fade_out * SR), n // 2)
    x[:fi] *= np.linspace(0, 1, fi)
    x[n - fo:] *= np.linspace(1, 0, fo)
    act = np.abs(x) > 0.05 * np.max(np.abs(x))
    rms = np.sqrt(np.mean(x[act] ** 2)) + 1e-12
    x = x * (10 ** (target_rms_db / 20) / rms)
    ceil = 10 ** (peak_db / 20)
    x = ceil * np.tanh(x / ceil)  # soft limiter: no clipping, no hard knee
    return x.astype(np.float32)


# ---------- the sounds ----------
def whoosh(dur, lo=350, hi=2200, q=1.0):
    n = int(dur * SR)
    centre = glide([(0, lo), (0.45, hi), (1, lo * 1.3)], n)
    # sweep a band-pass by mixing a few fixed bands with moving gains: cheap, smooth, no zipper noise
    bands = np.geomspace(lo * 0.7, hi * 1.2, 7)
    x = np.zeros(n)
    for b in bands:
        y = bandpass(noise(n), b * 0.75, b * 1.3, 2)
        g = np.exp(-((np.log(centre / b)) ** 2) / (2 * 0.35 ** 2))
        x += y * g
    return x * swell(n, 0.45, 0.55) ** 1.5


def rub():
    n = int(0.7 * SR)
    x = bandpass(noise(n), 900, 3200, 2)
    am = 0.55 + 0.45 * np.abs(np.sin(2 * np.pi * 5.5 * t_axis(0.7)))
    return x * am * swell(n, 0.3, 0.5)


def yawn():
    dur = 1.15
    n = int(dur * SR)
    f0 = glide([(0, 210), (0.35, 310), (0.7, 280), (1, 175)], n) * vibrato(n, 5, 0.012, 0.3)
    src = osc(f0, "saw") + 0.25 * noise(n)
    # open "aaah": F1 rises as the mouth opens, then closes again
    out = np.zeros(n)
    for k in range(4):
        sl = slice(k * n // 4, (k + 1) * n // 4 + (n // 16 if k < 3 else 0))
        f1 = [650, 850, 800, 520][k]
        out[sl] += formants(src[sl], [(f1, 180, 1.0), (1250, 260, 0.45), (2600, 350, 0.18)])
    return out * swell(n, 0.3, 0.45)


def jelly_stretch():
    n = int(0.36 * SR)
    f = glide([(0, 170), (1, 330)], n) * vibrato(n, 9, 0.05)
    return (osc(f) + 0.35 * osc(2 * f)) * swell(n, 0.4, 0.4)


def jelly_pop(f_lo=320, f_hi=900, dur=0.16):
    n = int(dur * SR)
    f = glide([(0, f_lo), (0.35, f_hi), (1, f_hi * 0.9)], n)
    return osc(f) * exp_env(n, 0.002, dur / 3.5)


def boing():
    dur = 0.65
    n = int(dur * SR)
    t = t_axis(dur)
    f = 240 + 150 * np.exp(-t * 8) * np.cos(2 * np.pi * 10 * t)
    return (osc(f) + 0.3 * osc(2 * f)) * exp_env(n, 0.003, 0.22)


def panel_slide():
    n = int(0.7 * SR)
    w = whoosh(0.7, 220, 1400)
    tone = osc(glide([(0, 180), (1, 260)], n)) * 0.25
    return w + tone * swell(n, 0.5, 0.5)


def thud(f_hi=130, f_lo=65, dur=0.2):
    n = int(dur * SR)
    return osc(glide([(0, f_hi), (1, f_lo)], n)) * exp_env(n, 0.003, dur / 4)


def panel_settle():
    x = thud(150, 70, 0.22)
    tick = bandpass(noise(int(0.05 * SR)), 1500, 3500) * exp_env(int(0.05 * SR), 0.001, 0.012)
    buf = blank(0.25)
    place(buf, x, 0)
    place(buf, tick, 0, 0.25)
    return buf


def think_hum():
    dur = 0.75
    n = int(dur * SR)
    f0 = glide([(0, 190), (0.45, 235), (1, 205)], n) * vibrato(n, 5, 0.01, 0.15)
    src = osc(f0, "saw")
    y = formants(src, [(300, 90, 1.0), (1000, 200, 0.25)])  # nasal "mmm": mostly low formant
    return sos_filter(y, "lowpass", 1400) * swell(n, 0.25, 0.4)


def chime(notes=(784, 1175), gap=0.11, tail=0.5):
    buf = blank(gap * len(notes) + tail)
    for i, f in enumerate(notes):
        place(buf, bell(f, tail, 0.16), i * gap, 1.0 - 0.15 * i)
    return buf


def stars_sparkle():
    dur = 0.8
    buf = blank(dur)
    freqs = [1318, 1568, 1976, 2349, 1760, 2637, 3136, 2093]
    for i, f in enumerate(freqs):
        place(buf, bell(f, 0.28, 0.07, ((1, 1), (2.01, 0.2))), 0.05 * i + RNG.uniform(0, 0.015), 0.55 - 0.03 * i)
    return buf


def soft_land():
    n = int(0.16 * SR)
    return thud(110, 60, 0.16) + 0.2 * bandpass(noise(n), 300, 900) * exp_env(n, 0.002, 0.03)


def sigh():
    dur = 1.0
    n = int(dur * SR)
    x = bandpass(noise(n), 500, 4200, 2)
    x += formants(noise(n), [(700, 300, 0.7), (1500, 400, 0.3)])
    f = glide([(0, 1.0), (1, 0.55)], n)  # exhale loses pressure
    return x * f * swell(n, 0.18, 0.7) ** 1.3


def pffff():
    """A05 'Pffff...': a soft lip-flutter exhale. Replaces a TTS line; procedural on purpose."""
    dur = 1.15
    n = int(dur * SR)
    t = t_axis(dur)
    flutter = 0.55 + 0.45 * np.sign(np.sin(2 * np.pi * glide([(0, 24), (0.5, 20), (1, 13)], n).cumsum() / SR)) * 0.5 + 0.0
    flutter = sos_filter(flutter, "lowpass", 60, 2)
    x = bandpass(noise(n), 400, 4500, 2) * flutter
    x += 0.5 * formants(noise(n), [(650, 280, 0.7), (1400, 400, 0.3)])
    env = np.exp(-t / 0.55) * np.clip(t / 0.06, 0, 1)
    return x * env


def heart_pop():
    buf = blank(0.4)
    place(buf, jelly_pop(380, 1050, 0.18), 0)
    place(buf, bell(1568, 0.3, 0.09, ((1, 1), (2.01, 0.25))), 0.06, 0.4)
    return buf


def heart_pulse():
    buf = blank(0.5)
    place(buf, thud(110, 70, 0.17), 0)
    place(buf, thud(95, 62, 0.17), 0.17, 0.75)
    return buf


def heart_fade():
    n = int(0.6 * SR)
    f = glide([(0, 1500), (1, 520)], n)
    return osc(f) * exp_env(n, 0.01, 0.2) * (0.6 + 0.4 * np.sin(2 * np.pi * 14 * t_axis(0.6)))


def giggle(syllables=4, f_start=330, rise=1.18, gap=0.092):
    buf = blank(gap * syllables + 0.12)
    for i in range(syllables):
        d = 0.075
        n = int(d * SR)
        f0 = glide([(0, f_start * rise ** (i * 0.3)), (1, f_start * rise ** (i * 0.3) * 1.12)], n)
        src = osc(f0, "saw") + 0.15 * noise(n)
        y = formants(src, [(330, 100, 1.0), (2300, 280, 0.55), (3100, 350, 0.2)])  # "i" vowel
        h = bandpass(noise(n), 1500, 4500) * np.exp(-np.arange(n) / SR / 0.012) * 0.4  # little "h" breath
        e = exp_env(n, 0.006, 0.03)
        place(buf, (y + h) * e, i * gap + RNG.uniform(0, 0.004), 1.0 - 0.06 * i)
    return buf


def startle():
    buf = blank(0.4)
    n = int(0.16 * SR)
    inhale = bandpass(noise(n), 1000, 4000) * swell(n, 0.8, 0.2)
    place(buf, inhale, 0, 0.7)
    n2 = int(0.14 * SR)
    f = glide([(0, 420), (1, 620)], n2)
    y = formants(osc(f, "saw"), [(450, 120, 1.0), (2100, 300, 0.4)])
    place(buf, y * exp_env(n2, 0.01, 0.06), 0.14, 0.9)
    return buf


def vanish():
    n = int(0.7 * SR)
    f = glide([(0, 1500), (1, 380)], n)
    return osc(f) * swell(n, 0.1, 0.8) * (0.7 + 0.3 * np.sin(2 * np.pi * 11 * t_axis(0.7)))


def appear():
    buf = blank(0.7)
    n = int(0.45 * SR)
    f = glide([(0, 380), (1, 1500)], n)
    place(buf, osc(f) * swell(n, 0.8, 0.2) * (0.7 + 0.3 * np.sin(2 * np.pi * 11 * t_axis(0.45))), 0)
    place(buf, jelly_pop(500, 1100, 0.14), 0.42, 0.9)
    return buf


def tada_small():
    return chime((659, 988, 1319), 0.09, 0.45)


def star_appear():
    return bell(2093, 0.55, 0.14, ((1, 1), (2.01, 0.3), (3.0, 0.1)))


def catch_star():
    buf = blank(0.5)
    place(buf, jelly_pop(400, 1000, 0.12), 0, 0.9)
    place(buf, bell(1760, 0.4, 0.1), 0.05, 0.5)
    return buf


def pat_happy():
    dur = 0.55
    n = int(dur * SR)
    f0 = glide([(0, 300), (0.4, 340), (1, 430)], n) * vibrato(n, 6, 0.02, 0.1)
    y = formants(osc(f0, "saw"), [(350, 100, 1.0), (1900, 260, 0.35)])
    return sos_filter(y, "lowpass", 3500) * swell(n, 0.25, 0.4)


def meow(f_scale=1.0, dur=0.55):
    n = int(dur * SR)
    f0 = glide([(0, 480), (0.35, 640), (1, 400)], n) * f_scale * vibrato(n, 6, 0.015, 0.2)
    src = osc(f0, "saw") + 0.1 * noise(n)
    out = np.zeros(n)
    k = 6
    t = np.arange(n) / n
    for i in range(k):  # "m-i-a-o": formants glide closed -> open -> closed
        pos = (i + 0.5) / k
        f1 = np.interp(pos, [0, 0.35, 0.7, 1], [350, 800, 700, 450])
        f2 = np.interp(pos, [0, 0.35, 0.7, 1], [2300, 1500, 1100, 1000])
        # filter the whole signal, then cross-fade the stages (no filter restarts => no clicks)
        w = np.clip(1 - np.abs(t - pos) * k, 0, 1)
        out += formants(src, [(f1, 140, 1.0), (f2, 260, 0.5), (3000, 400, 0.12)]) * w
    return out * swell(n, 0.12, 0.4)


def bark(count=1, soft=True):
    buf = blank(0.3 * count + 0.15)
    for i in range(count):
        d = 0.14
        n = int(d * SR)
        f0 = glide([(0, 280), (1, 170)], n)
        src = osc(f0, "saw") + 0.3 * noise(n)
        y = formants(src, [(620, 200, 1.0), (1050, 250, 0.7), (2400, 400, 0.15)])
        place(buf, sos_filter(y, "lowpass", 3200 if soft else 5000) * exp_env(n, 0.006, 0.05), i * 0.19, 1.0 - 0.1 * i)
    return buf


def chirp(variant="a"):
    notes = {"a": [(3000, 4200), (3400, 4600), (4400, 3300)], "b": [(3600, 4300), (4300, 3500)], "c": [(3300, 4000)]}[variant]
    buf = blank(0.12 * len(notes) + 0.1)
    for i, (a, b) in enumerate(notes):
        d = 0.075
        n = int(d * SR)
        f = glide([(0, a), (1, b)], n)
        y = osc(f * (1 + 0.04 * np.sin(2 * np.pi * 45 * t_axis(d)))) * exp_env(n, 0.004, 0.03)
        place(buf, y, i * 0.115)
    return buf


def window_close():
    buf = blank(0.3)
    place(buf, jelly_pop(620, 380, 0.14), 0, 0.8)
    place(buf, thud(120, 70, 0.14), 0.07, 0.8)
    return buf


def drag_loop_tone():
    n = int(0.3 * SR)
    f = glide([(0, 150), (1, 210)], n) * vibrato(n, 8, 0.04)
    return osc(f) * swell(n, 0.45, 0.45)


# name -> (builder, level dB RMS, description). Quieter sounds (ambient motion) sit lower so they never fight a voice line.
SOUNDS = {
    "rub":            (rub,                          -30, "A01 stretching: soft cloth rub"),
    "yawn":           (yawn,                         -24, "A01 stretching: soft yawn"),
    "whoosh_short":   (lambda: whoosh(0.4),          -29, "light flight whoosh"),
    "whoosh_long":    (lambda: whoosh(0.9, 300, 1800), -29, "longer flight whoosh"),
    "jelly_stretch":  (jelly_stretch,                -25, "I01 jelly stretching under the drag"),
    "jelly_pop":      (jelly_pop,                    -24, "small jelly pop"),
    "boing":          (boing,                        -24, "I02 release rebound"),
    "panel_slide":    (panel_slide,                  -27, "A02 pulling the panel in"),
    "panel_settle":   (panel_settle,                 -25, "A02 panel settles"),
    "think_hum":      (think_hum,                    -25, "A04 thinking hum"),
    "chime_review":   (chime,                        -27, "R01 ready-to-review chime"),
    "stars_sparkle":  (stars_sparkle,                -29, "A03 stars"),
    "soft_land":      (soft_land,                    -26, "soft landing"),
    "sigh":           (sigh,                         -29, "tired sigh (sleep, depleted)"),
    "heart_pop":      (heart_pop,                    -25, "E01 heart appears"),
    "heart_pulse":    (heart_pulse,                  -27, "E01 heart pulse"),
    "heart_fade":     (heart_fade,                   -30, "E01 heart fades"),
    "giggle_a":       (lambda: giggle(4, 330),       -25, "giggle, four syllables"),
    "giggle_b":       (lambda: giggle(3, 350, 1.14), -25, "giggle, three syllables"),
    "giggle_c":       (lambda: giggle(2, 320, 1.1, 0.1), -27, "sheepish short giggle"),
    "startle":        (startle,                      -25, "surprise gasp"),
    "vanish":         (vanish,                       -28, "E07 fade out"),
    "appear":         (appear,                       -26, "E07 fade in"),
    "tada_small":     (tada_small,                   -27, "E07 little ta-da"),
    "star_appear":    (star_appear,                  -29, "E08 star appears"),
    "catch_star":     (catch_star,                   -26, "E08 catches the star"),
    "pat_happy":      (pat_happy,                    -25, "I03 happy under the head pat"),
    "meow_a":         (lambda: meow(1.0, 0.55),      -26, "E04 cat meow"),
    "meow_b":         (lambda: meow(1.12, 0.38),     -28, "E04 cat, short goodbye meow"),
    "bark_single":    (lambda: bark(1),              -26, "E05 soft playful yip"),
    "bark_double":    (lambda: bark(2),              -26, "E05 play-bow bark"),
    "chirp_a":        (lambda: chirp("a"),           -29, "E06 bird, three notes"),
    "chirp_b":        (lambda: chirp("b"),           -29, "E06 bird, two notes"),
    "chirp_c":        (lambda: chirp("c"),           -30, "E06 bird, goodbye peep"),
    "window_close":   (window_close,                 -26, "A02_Out window closing"),
    "pffff":          (pffff,                        -24, "A05 depleted 'Pffff...' (procedural, language independent)"),
}


def write_wav(path, x):
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes((np.clip(x, -1, 1) * 32767).astype("<i2").tobytes())


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--out", required=True)
    a = p.parse_args()
    os.makedirs(a.out, exist_ok=True)
    for name, (fn, level, _) in SOUNDS.items():
        x = finish(fn(), target_rms_db=level)
        write_wav(os.path.join(a.out, f"{name}.wav"), x)
        print(f"{name:14s} {len(x) / SR:5.2f}s peak {20 * np.log10(np.max(np.abs(x))):6.1f} dB")


if __name__ == "__main__":
    main()
