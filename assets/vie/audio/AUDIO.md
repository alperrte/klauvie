# Vie voice and sound

Prerecorded, local audio only. Nothing here needs a runtime API, internet, a token or a speech model.

| Set | State |
|---|---|
| Vie's voice (KL-016): 16 events, Turkish and English, 32 lines | Used by the app when present. Never in Git. In an installer only through `--voices`, see below |
| 35 procedural sound effects and `voice/A05_pffff.ogg` (KL-014F) | In the repository, not wired into the app |
| Chatterbox clips (KL-014F) | Rejected by the owner and removed from history (KL-014G.3). See the record at the end |

An automatic check can show that a file decodes, matches its text by name and has the right level. It cannot judge
pronunciation or character: only the owner's ear can.

## Vie's voice (KL-016)

One voice, Vie, with one recording per event and language. There are no alternative voices or voice packs in the
first release. This replaces the earlier proposal of 340 recordings and the 12 recordings of KL-014G.

[voice_lines.json](voice_lines.json) lists every event, its text in both languages and the target format. File names are
`vie_<tr|en>_<event>.ogg`:

| Event | Lines |
|---|---|
| `claude_question`, `codex_question` | a question is waiting |
| `claude_permission` | an approval is waiting. There is no Codex line: Codex permission requests are not supported today |
| `claude_review`, `codex_review` | the turn stopped and can be reviewed. Never "done" or "succeeded" |
| `claude_limit_75/90/reached/renewed`, `codex_limit_75/90/reached/renewed` | plan limit notices |
| `setup_welcome`, `setup_verified`, `setup_ready` | first setup |

### Build the set

```
python assets/vie/build/vie_voice_build.py --source <folder with TR and EN> \
       --out apps/desktop/src/assets/vie/voice-local --report <file outside the repository>.json
```

Needs ffmpeg/ffprobe on PATH and numpy. The source folder is only read.

1. **Match.** A recording is matched by the words in its file name; emotion tags, case, punctuation and Unicode
   variants are ignored. A file that is missing, doubled or not fully downloaded from OneDrive is reported and never
   replaced by another. Exit code 1 means the set is not complete.
2. **Trim.** Only silence outside the speech (below -50 dB of the clip's loudest 10 ms) is shortened, keeping 50 ms before
   and 120 ms after. Breaths and pauses inside a line are untouched.
3. **Level.** One constant gain per clip to -20 LUFS, never above -1.5 dBTP. No compression, noise reduction, pitch or
   tempo change. Short clips have few loudness blocks, so each is also measured four times in a row; both readings
   must agree within 0.5 LU.
4. **Encode.** Ogg Opus, mono, 48 kHz, 48 kbps VBR, no metadata.
5. **Check.** The encoded file is decoded and measured again: level, peak, clipped samples, silent start and end, and an
   unchanged speech length.
6. **Mouth.** `voice_envelopes.json` gets a 0..1 mouth opening per 1/30 s for each line, from the energy between 150 Hz
   and 4 kHz. Breaths, "s" sounds and pauses leave the mouth closed; the last frame is always closed.

The report holds local paths and hashes of the owner's recordings, so the script refuses to write it into the
repository.

### Licence and distribution

Public ElevenLabs pages, read on 2026-12-26. This is a reading of their pages, not legal advice.

| Question | What the pages say |
|---|---|
| Who owns the audio | The user keeps the rights in the output and is responsible for checking it before it is distributed ([terms](https://elevenlabs.io/terms-of-use), 9 October 2026) |
| Commercial use | Paid plans only, and not for output of beta services ([terms](https://elevenlabs.io/terms-of-use), [help](https://help.elevenlabs.io/hc/en-us/articles/13313564601361)). The [model list](https://elevenlabs.io/docs/overview/models) does not mark the v4 models as beta |
| After the subscription ends | Audio made during a paid subscription stays usable without an end date ([help](https://help.elevenlabs.io/hc/en-us/articles/13313564601361)) |
| Attribution | Required for audio made on the free plan. No general requirement found for paid plans |
| Shipping inside an app | No clause names speech recordings inside an app. The [terms](https://elevenlabs.io/terms-of-use) allow commercial use on a paid plan and use of downloaded output outside the service, under the terms and the [use policy](https://elevenlabs.io/use-policy). The ban on offering audio on its own is written for sound effects, not for speech ([product terms](https://elevenlabs.io/creative-terms)) |
| Passing the audio on to users | Not on terms more permissive than ElevenLabs' own ([use policy](https://elevenlabs.io/use-policy), section 12). ASSET_LICENSES.md therefore binds the voice to both documents |
| Audio files in a public repository, or under an open-source licence | Not answered. The [use policy](https://elevenlabs.io/use-policy) forbids putting output into a dataset for AI training, which an open licence cannot promise |

**What the owner states** (2026-12-25, confirmed again on 2026-12-26): all 32 recordings were made during a paid Starter
subscription, with an original synthetic voice from Voice Design that imitates no real person. No recording from the free plan is used.

**What was decided:** the recordings are part of Klauvie's installer. They do not go into the repository, and the MIT
licence does not cover them: [ASSET_LICENSES.md](../../../ASSET_LICENSES.md) does. Nobody has asked ElevenLabs.

### Three kinds of build

| Build | Recordings |
|---|---|
| From the public source, also in CI | None. Vie stays silent and Settings says so |
| The owner's own copy | Whatever is in `apps/desktop/src/assets/vie/voice-local/` |
| An installer to publish | Exactly the files in [release_voices.json](release_voices.json), taken from a folder the owner names |

```
npm run check:voices -- <folder>                        # the permitted files, by name and SHA-256
npm run installer -- prerelease --voices <folder>       # an installer that speaks
npm run check:voices -- <folder> --write                # after a change of the set: list the new files
```

- `voice-local/` is in `.gitignore`, and `npm run check:dist` fails when a recording, its envelope data or its name is in
  `dist`.
- The installer refuses to start in a checkout that has a `voice-local/`, so recordings cannot slip in. It copies the
  permitted files for one build, compares the recordings in the finished front end with the list and removes the copy.
- `release_voices.json` holds names and hashes only.

## Sound effects (procedural, 35 files)

Wake/stretch: `rub`, `yawn`. Flight: `whoosh_short`, `whoosh_long`. Jelly: `jelly_stretch`, `jelly_pop`, `boing`.
Panel: `panel_slide`, `panel_settle`, `window_close`. Moods: `think_hum`, `chime_review`, `stars_sparkle`, `soft_land`,
`sigh`, `startle`. Heart: `heart_pop`, `heart_pulse`, `heart_fade`. Giggle: `giggle_a/b/c`. Vanish: `vanish`, `appear`.
Star: `tada_small`, `star_appear`, `catch_star`. Touch: `pat_happy`. Companions: `meow_a/b`, `bark_single/double`,
`chirp_a/b/c`. Blinks and idle are intentionally silent. Level: -25..-35 LUFS raw, then one uniform +6 dB lift
(`SFX_LIFT_DB`), all peaks <= -3.5 dB.

## Using the cue map

`cue_map.json` lists per animation clip the sounds to start, by manifest cue name (`cue` + `nth`) or by `at_s`, with
`offset_s`, `gain_db`, and `when: "voice_off"` for sounds that should only play if no voice is active.
`voice_ducking` (default -10 dB, 20 ms attack, 150 ms release) lowers SFX while a voice line is playing so the two
do not mask each other. Manifest `time_s` = (frame - 1) / 30.

Intentionally unmapped: notice, bye, mischief, curious, blinks, idle.

## Record: the rejected Chatterbox set (KL-014F)

The 42 clips are gone. `audio_manifest.json`, `mouth_envelopes.json` and `cue_map.json` still name them as a record of how
that set was built; the app reads none of these files. `vie_audio_tts.py` and `vie_audio_pack.py` belong to it.

### Tools and the four licences

Everything below ran on the owner's machine, **at build time only**, in a separate venv outside the repo
(since removed). Nothing from this table ships in the app.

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

### How it was made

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
