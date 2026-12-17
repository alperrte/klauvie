# Vie voice and sound (KL-014F)

Pre-generated, local audio files for Vie. Nothing here needs a runtime API, internet, a token or a TTS model.
The files are **not wired into the app**: no sound manager, no settings screen (KL-014G / KL-016).

> **Listening status.** The author of this set (an AI agent) cannot hear audio. Quality was checked with
> numbers (LUFS, peak), spectrogram images and an ASR round trip only. **No one has listened to these files yet.**
> The owner's listening review is the real quality gate. Pronunciation, charm and "is this Vie" are unverified.

> **KL-014G.3:** the Chatterbox voice clips described below were rejected and are no longer in the repository.
> The tables, cue map, mouth envelopes and manifest still name them as a record of how the set was built; the app
> does not load them. The procedural `voice/A05_pffff.ogg` and the 35 sound effects remain.

## Contents

```
audio/
  voice/{tr,en}/<LINE>_<personality>.ogg   REMOVED: the 42 Chatterbox clips were rejected by the owner and taken out
                                           of git history before the first push (KL-014G.3). Not tracked, not shipped.
  voice/A05_pffff.ogg                      procedural breath, language independent
  sfx/*.ogg                                35 sound effects
  cue_map.json                             which sound plays on which clip cue, with gain and ducking
  mouth_envelopes.json                     30 fps mouth-open amounts per voice clip (data only)
  audio_manifest.json                      per-file duration, LUFS, peak, bytes, source, ASR text, clip-fit table
```

Total: 78 files, **0.36 MB** (budget 5 MB). Ogg Opus, mono. Voice 28 kbps (24 kHz source), SFX 40 kbps (44.1 kHz source).

### Voice lines

| Clip | TR | EN | Nickname forms |
|---|---|---|---|
| A01 WakeUp | Hemen işe koyuluyorum, Boss! | Let's get to work, Boss! | `A01` and `A01_noname` |
| A02 NotificationPull | Heyyy, sana bir soru varr! | Heyyy, there's a question for you! | none |
| A03 Celebration | Yup yup, bittiii! | Yup yup, all doneee! | none, **not automatic** |
| A04 Thinking | Hmm... Bir onay gerekiyor. | Hmm... They need your approval. | none |
| A05 Depleted | Pffff... | Pffff... | none, **not automatic** |
| R01 ReadyToReview | Bir göz atar mısın, Boss? | Take a look, Boss? | `R01` and `R01_noname` |

"Boss" is the default nickname and is baked into the audio. There is **no runtime TTS**: when the user sets another
nickname, the app plays the `_noname` clip (or shows the text only). The existing automatic-trigger contracts are
unchanged; A03 and A05 stay closed to auto-triggering (`cue_map.json` -> `lines.*.automatic`).

Each line exists in three personalities of the same voice: `calm`, `balanced`, `playful` (differ only by Chatterbox
`exaggeration` / `cfg_weight`: 0.35/0.30, 0.60/0.25, 0.85/0.15). The voice never carries information alone;
every line has a visible text equivalent.

### Sound effects (procedural, 35 files)

Wake/stretch: `rub`, `yawn`. Flight: `whoosh_short`, `whoosh_long`. Jelly: `jelly_stretch`, `jelly_pop`, `boing`.
Panel: `panel_slide`, `panel_settle`, `window_close`. Moods: `think_hum`, `chime_review`, `stars_sparkle`, `soft_land`,
`sigh`, `startle`. Heart: `heart_pop`, `heart_pulse`, `heart_fade`. Giggle: `giggle_a/b/c`. Vanish: `vanish`, `appear`.
Star: `tada_small`, `star_appear`, `catch_star`. Touch: `pat_happy`. Companions: `meow_a/b`, `bark_single/double`,
`chirp_a/b/c`. Blinks and idle are intentionally silent. Level: -25..-35 LUFS raw, then one uniform +6 dB lift
(`SFX_LIFT_DB`), all peaks <= -3.5 dB.

## Tools and the four licences

Everything below ran on the owner's machine, **at build time only**, in a separate venv outside the repo
(`%LOCALAPPDATA%\KlauvieDevTools\vie-tts\`). Nothing from this table ships in the app.

| Layer | Software licence | Model weights | The voice | Output distribution |
|---|---|---|---|---|
| Chatterbox Multilingual (ResembleAI), TR + EN speech | MIT | MIT | cloned from the reference below (no real person, no mascot) | generated audio is ours; see watermark note |
| Kokoro-82M, `af_heart` voice, reference clip only | Apache-2.0 | Apache-2.0 (trained on permissive / non-copyrighted audio per its card) | Kokoro's own synthetic voice | the reference clip is not shipped |
| Whisper-small (OpenAI), ASR quality check | MIT | MIT | n/a | not shipped |
| SFX synthesis (numpy / scipy) | BSD | none | none | original, no samples, no models |

Not used: Qwen3-TTS and Kokoro for Turkish (no Turkish support); Chatterbox's built-in default voice (origin
undocumented); any paid or hosted API.

Remaining risks to keep in the open:

- **PerTh watermark.** Chatterbox embeds an imperceptible watermark in every output. It survives MP3. There is no
  documented switch to remove it. Disclose it; it does not affect the MIT licence.
- **Training data.** Chatterbox's card says "freely available internet data". Licence of the weights is MIT, but the
  provenance of the training audio is not itemised. Residual risk, accepted for a mascot voice.
- **Project status.** The Chatterbox repository is marked as retired research. Pin the venv versions if the set is rebuilt.
- **espeak-ng (GPL)** is used by Kokoro's phonemizer at build time to make the English reference clip. It is a build
  tool, not linked into or shipped with Klauvie, and not part of the output.
- **Voice identity.** No real person, celebrity or other brand mascot was used as reference.
- Build-time downloads (outside repo, not shipped): torch, chatterbox-tts, kokoro, spaCy `en_core_web_sm`,
  pkuseg `spacy_ontonotes`, `openai/whisper-small`.

## How it was made

1. Reference: Kokoro `af_heart` English sentence (7.7 s) -> `ref_af_heart.wav` (scratch).
2. Chatterbox Multilingual clones that reference for each TR/EN line, 3 takes per (line, language, personality),
   seeds `1400 + k`; groups that failed ASR got 4 extra takes (178 takes total).
3. Whisper-small transcribes every take. Take choice: highest text similarity first (elongations such as "Heyyy" are
   normalised), the key content word must be heard (koyuluyorum, soru/question, onay/approval, atar, look),
   then the shortest take (no tails).
4. Processing: DC removal, 70 Hz high-pass, 9.5 kHz low-pass (no harsh top), silence trim (30 ms lead, 70 ms tail),
   internal pauses capped at 0.40 s, 8 ms fade-in / 45 ms fade-out, -18 LUFS integrated, soft ceiling at -1.5 dB.
5. `A05` and all SFX are procedural (`build/vie_audio_sfx.py`, seed 14).
6. `build/vie_audio_pack.py` encodes the Opus files, measures them after decoding, writes the manifests and builds the
   review mixes.

Measured on the decoded Opus: voice -17.9..-19.4 LUFS (consistent), peaks -1.5..-5.2 dB, A05 pffff -21.1 LUFS.
Review mixes: core -19.4 LUFS / -5.0 dB peak, eggs -24.7 / -10.5, nothing clips.

## Using the cue map

`cue_map.json` lists per animation clip the sounds to start, by manifest cue name (`cue` + `nth`) or by `at_s`, with
`offset_s`, `gain_db`, and `when: "voice_off"` for sounds that should only play if no voice is active.
`voice_ducking` (default -10 dB, 20 ms attack, 150 ms release) lowers SFX while a voice line is playing so the two
do not mask each other. Manifest `time_s` = (frame - 1) / 30.

Intentionally unmapped: notice, bye, mischief, curious, blinks, idle.

## Mouth sync (simple, honest)

`mouth_envelopes.json` gives a 0..1 mouth-open value per 30 fps frame for each voice clip (signal energy with fast
attack and slower release). It is data only: no video was re-rendered with it, and V5 / the approved clips were not
changed.

Finding: the approved clips have no speaking mouth at most voice cues. Measured mouth-open windows (> 0.15):
A02_In 0.37-2.57 s and A05 0.23-1.97 s roughly fit their lines; A01 (0.87-1.70 s) is the yawn, A03 only 1.10-1.17 s,
A04, R01 and I03 none; E10 0.07-1.30 s. So the mouth match is partial. Fixing it needs an animation revision (out of
scope for KL-014F).

Line length against the clip (balanced, spill past the clip's end): A01 0.74 EN / 1.15 TR s, A03 1.64 / 0.80 s,
A02_In 1.24 / 0.66 s (the Hold segment absorbs it), A04_In 1.57 / 2.48 s (Hold absorbs it), A05 and R01 fit.
Nothing was time-stretched. See `audio_manifest.json` -> `voice_fit_to_clip`.

## Reserved for KL-014G / KL-016 (not built)

| Setting | Where it plugs in |
|---|---|
| Master volume | one gain over the whole mix |
| Voice volume and SFX volume (independent) | `kind: voice` vs `kind: sfx` assets and `voice_ducking` |
| Easter-egg sounds on/off (separate) | clips with `category: egg` / `interaction` in `cue_map.json` |
| Silent mode | mute everything; text and visuals stay |
| TR / EN voice | `voice/{tr,en}/` folder |
| Calm / balanced / playful | file suffix `_calm` / `_balanced` / `_playful` |
| Nickname | `Boss` baked in; `_noname` variants otherwise |

## Known gaps

- Not listened to by anyone (see top).
- ASR drops the short "Hmm" in A04 TR and hears A03 as "Yupyup bitti" / "yuppie-yupp all denee" (EN calm, similarity
  0.84). Pronunciation of the invented words is uncertain.
- Some picks contain a long breath or tail: `A01_noname` EN balanced (2.65 s) and playful (3.40 s), TR playful
  (2.61 s). `A01_noname` EN calm (0.99 s) is the clean one.
- Line length vs clip length, and the missing speaking mouth, as above.
- E03 sound cues use only fly/return whooshes (E03 has a known performance issue, untouched).

## Rebuild

```
# venv (outside the repo): torch cu128, chatterbox-tts, kokoro, transformers, pyloudnorm, soundfile
python assets/vie/build/vie_audio_sfx.py                       # SFX wavs (numpy/scipy)
python assets/vie/build/vie_audio_tts.py gen <ref.wav> <takes_dir> <end_take>
python assets/vie/build/vie_audio_tts.py asr <takes_dir>
python assets/vie/build/vie_audio_pack.py --takes <takes_dir> --sfx <sfx_wav_dir> --ffmpeg <ffmpeg.exe> \
       --work <scratch> --review design/vie-3d/review/audio
node assets/vie/build/vie_audio_mouth.mjs                      # measures mouth windows in the approved clips
```

Review mixes (`design/vie-3d/review/audio/`, gitignored): `Vie_voice_TR.mp3`, `Vie_voice_EN.mp3`,
`Vie_voice_personalities.mp3`, `Vie_sfx_all.mp3` (+ `_index.txt`), `Vie_A02_signature_audio.mp3`,
`Vie_A02_signature_with_audio.mp4`, `Vie_core_with_audio.mp4` (TR) and `_EN.mp4`, `Vie_eggs_with_audio.mp4`.
The core film is rebuilt from the individual core clips (1280x720), so it is not the same cut as `Vie_core_all.mp4`.
