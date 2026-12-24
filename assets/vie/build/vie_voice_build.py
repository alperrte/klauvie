"""Builds Vie's local voice set from the owner's recordings.

    python vie_voice_build.py --source <folder with TR and EN> --out <voice-local folder> --report <file.json>

Needs ffmpeg and ffprobe on PATH and numpy. The source folder is only read. Recordings are matched
by the words in their file name (see ../audio/voice_lines.json); a missing or doubtful one is
reported and never replaced by another. The report names source files, so it must be written
outside the repository. Exit code 1: at least one line has no usable recording.

Levels are set with one constant gain per clip: no compression, noise reduction or time change.
"""
import argparse
import concurrent.futures
import hashlib
import json
import math
import os
import re
import subprocess
import sys
import unicodedata
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
MANIFEST = HERE.parent / 'audio' / 'voice_lines.json'
RATE = 48000
LANGUAGES = ('tr', 'en')

# Windows marks a OneDrive file that is not fully on disk with one of these attributes.
NOT_LOCAL = 0x1000 | 0x40000 | 0x400000

# Silence is measured in 10 ms windows against the clip's loudest one.
WINDOW = RATE // 100
SPEECH_DB = -50
KEEP_LEAD_S = 0.05
KEEP_TAIL_S = 0.12
FADE_S = 0.01

# Mouth envelope: the vowel band only, so breaths and "s" sounds do not open the mouth.
FPS = 30
VOICE_BAND = (150, 4000)
ATTACK, RELEASE = 0.7, 0.45
MOUTH_CLOSED = 0.08

LOUDNESS_TOLERANCE = 0.5


def run(command, data=None):
    done = subprocess.run(command, input=data, capture_output=True, check=False)
    if done.returncode != 0:
        raise RuntimeError(done.stderr.decode('utf-8', 'replace').strip()[-300:])
    return done


def words(text):
    """The spoken words only: no [emotion tags], case, punctuation or Unicode variants."""
    text = unicodedata.normalize('NFC', re.sub(r'\[[^\]]*\]', ' ', text))
    text = text.replace('İ', 'i').casefold().replace('’', "'")
    return ' '.join(re.sub(r"[^\w']+", ' ', text).split())


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def is_local(path):
    return not getattr(os.stat(path), 'st_file_attributes', 0) & NOT_LOCAL


def decode(path):
    raw = run(['ffmpeg', '-v', 'error', '-xerror', '-i', str(path),
               '-f', 'f32le', '-ac', '1', '-ar', str(RATE), '-']).stdout
    return np.frombuffer(raw, np.float32).astype(np.float64)


def loudness(samples):
    """Integrated loudness (LUFS) and true peak (dBTP), ITU-R BS.1770 as measured by ffmpeg."""
    log = run(['ffmpeg', '-hide_banner', '-nostats', '-f', 'f32le', '-ar', str(RATE), '-ac', '1',
               '-i', '-', '-af', 'ebur128=peak=true', '-f', 'null', '-'],
              samples.astype(np.float32).tobytes()).stderr.decode('utf-8', 'replace')
    return (float(re.findall(r'I:\s+(-?[\d.]+) LUFS', log)[-1]),
            float(re.findall(r'Peak:\s+(-?[\d.]+) dBFS', log)[-1]))


def level_db(samples):
    count = max(1, len(samples) // WINDOW)
    padded = np.resize(samples, count * WINDOW) if len(samples) < WINDOW else samples[:count * WINDOW]
    rms = np.sqrt((padded.reshape(count, WINDOW) ** 2).mean(1)) + 1e-9
    return 20 * np.log10(rms / rms.max())


def speech_span(samples):
    loud = np.flatnonzero(level_db(samples) > SPEECH_DB)
    return loud[0] * WINDOW, min(len(samples), (loud[-1] + 1) * WINDOW)


def trim(samples):
    """Shortens only the silence outside the speech; the fades stay inside what is left of it."""
    first, last = speech_span(samples)
    start = max(0, first - int(KEEP_LEAD_S * RATE))
    end = min(len(samples), last + int(KEEP_TAIL_S * RATE))
    cut = samples[start:end].copy()
    fade_in = min(int(FADE_S * RATE), first - start)
    fade_out = min(int(FADE_S * RATE), end - last)
    if fade_in:
        cut[:fade_in] *= np.linspace(0, 1, fade_in)
    if fade_out:
        cut[-fade_out:] *= np.linspace(1, 0, fade_out)
    return cut


def envelope(samples):
    """How far the mouth opens, 0..1 at 30 fps. Always closed in the last frame."""
    spectrum = np.fft.rfft(samples)
    hz = np.fft.rfftfreq(len(samples), 1 / RATE)
    spectrum[(hz < VOICE_BAND[0]) | (hz > VOICE_BAND[1])] = 0
    voice = np.fft.irfft(spectrum, len(samples))
    step = RATE // FPS
    count = math.ceil(len(samples) / step)
    padded = np.pad(voice, (0, count * step - len(voice)))
    rms = np.sqrt((padded.reshape(count, step) ** 2).mean(1))
    target = np.clip(rms / np.percentile(rms[rms > rms.max() * 0.05], 95), 0, 1) ** 0.8
    target[target < MOUTH_CLOSED] = 0
    level, out = 0.0, []
    for value in target:
        level += (value - level) * (ATTACK if value > level else RELEASE)
        out.append(round(level, 2) if level >= MOUTH_CLOSED else 0.0)
    out[-1] = 0.0
    return out


def describe(path):
    data = json.loads(run(['ffprobe', '-v', 'error', '-show_streams', '-show_format',
                           '-of', 'json', str(path)]).stdout)
    stream = data['streams'][0]
    samples = decode(path)
    lufs, peak = loudness(samples)
    first, last = speech_span(samples)
    db = level_db(samples)
    return samples, {
        'codec': stream['codec_name'],
        'durationS': round(len(samples) / RATE, 3),
        'bytes': os.path.getsize(path),
        'sampleRate': int(stream['sample_rate']),
        'channels': stream['channels'],
        'lufs': lufs,
        # A short clip has few gating blocks; played four times over it must measure the same.
        'lufsRepeated': loudness(np.tile(samples, 4))[0],
        'truePeakDb': peak,
        'clippedSamples': int((np.abs(samples) >= 0.999).sum()),
        'leadSilenceS': round(first / RATE, 3),
        'tailSilenceS': round((len(samples) - last) / RATE, 3),
        'startDb': round(float(db[0]), 1),
        'endDb': round(float(db[-1]), 1),
        'sha256': sha256(path),
    }


def problems(source, output, target):
    found = []
    if output['clippedSamples']:
        found.append('clipping')
    if output['truePeakDb'] > target['truePeakDb']:
        found.append('true peak too high')
    if abs(output['lufs'] - target['lufs']) > LOUDNESS_TOLERANCE:
        found.append('loudness off target')
    if abs(output['lufs'] - output['lufsRepeated']) > LOUDNESS_TOLERANCE:
        found.append('loudness reading not reliable')
    if max(output['startDb'], output['endDb']) > SPEECH_DB + 10:
        found.append('starts or ends inside speech')
    spoken = lambda part: part['durationS'] - part['leadSilenceS'] - part['tailSilenceS']
    if abs(spoken(source) - spoken(output)) > 0.06:
        found.append('speech length changed')
    return found


def build(entry, out, target):
    samples, source = describe(entry['path'])
    cut = trim(samples)
    lufs, peak = loudness(cut)
    gain = min(target['lufs'] - lufs, target['truePeakDb'] - 0.5 - peak)
    cut = cut * 10 ** (gain / 20)
    file = out / f"{entry['name']}.ogg"
    run(['ffmpeg', '-v', 'error', '-y', '-f', 'f32le', '-ar', str(RATE), '-ac', '1', '-i', '-',
         '-map_metadata', '-1', '-fflags', '+bitexact', '-c:a', 'libopus', '-ac', '1',
         '-b:a', f"{target['bitrateKbps']}k", '-vbr', 'on', '-application', 'audio', str(file)],
        cut.astype(np.float32).tobytes())
    encoded, output = describe(file)
    return {'gainDb': round(gain, 2), 'source': source, 'output': output,
            'problems': problems(source, output, target)}, {
        'durationMs': round(len(encoded) / RATE * 1000), 'fps': FPS, 'envelope': envelope(encoded)}


def match(source, manifest):
    """One entry per expected line, with its only recording or the reason there is none."""
    entries, unused = [], []
    for language in LANGUAGES:
        files = {}
        for path in sorted((source / language.upper()).glob('*.mp3')):
            files.setdefault(words(path.stem), []).append(path)
        for event, line in manifest['lines'].items():
            text = line[language]
            found = files.pop(words(text.get('fileText', text['text'])), [])
            entry = {'name': f'vie_{language}_{event}', 'language': language, 'event': event,
                     'text': text['text']}
            if len(found) != 1:
                entry['problems'] = ['no recording' if not found else 'more than one recording']
            elif not is_local(found[0]):
                entry['problems'] = ['not fully downloaded']
            else:
                entry['path'] = found[0]
                entry['match'] = ('file name differs from the line' if 'fileText' in text
                                  else 'exact words')
            entries.append(entry)
        unused += [str(path) for paths in files.values() for path in paths]
    return entries, unused


def main():
    parser = argparse.ArgumentParser(description='Builds the local Vie voice set.')
    for name in ('source', 'out', 'report'):
        parser.add_argument(f'--{name}', type=Path, required=True)
    options = parser.parse_args()
    if options.report.resolve().is_relative_to(REPO):
        parser.error('--report must be outside the repository')
    if options.out.resolve().is_relative_to(options.source.resolve()):
        parser.error('--out must not be inside --source')

    manifest = json.loads(MANIFEST.read_text('utf-8'))
    entries, unused = match(options.source, manifest)
    options.out.mkdir(parents=True, exist_ok=True)
    ready = [entry for entry in entries if 'path' in entry]
    envelopes = {}
    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        jobs = {entry['name']: pool.submit(build, entry, options.out, manifest['target']) for entry in ready}
        for entry in ready:
            entry['sourceFile'] = str(entry.pop('path'))
            try:
                measured, envelopes[entry['name']] = jobs[entry['name']].result()
                entry.update(measured)
            except (RuntimeError, ValueError, IndexError) as error:
                entry['problems'] = [f'not usable: {error}']
    (options.out / 'voice_envelopes.json').write_text(json.dumps(envelopes) + '\n', 'utf-8')

    total = sum(entry['output']['bytes'] for entry in entries if 'output' in entry)
    options.report.parent.mkdir(parents=True, exist_ok=True)
    options.report.write_text(json.dumps(
        {'expected': len(entries), 'built': len(envelopes), 'totalBytes': total,
         'unusedSources': unused, 'lines': entries}, ensure_ascii=False, indent=1), 'utf-8')

    for entry in entries:
        if entry['problems']:
            print(f"{entry['name']}: {', '.join(entry['problems'])}")
    print(f'{len(envelopes)}/{len(entries)} lines built, {total / 1024:.0f} KB, {len(unused)} unused source files')
    return 0 if len(envelopes) == len(entries) and not any(e['problems'] for e in entries) else 1


if __name__ == '__main__':
    sys.exit(main())
