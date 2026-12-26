# Assets and their licences

The [MIT License](LICENSE) covers the code of Klauvie. It does not cover Vie, the pictures, the logo or the voice. This page says what applies to them.

| What | Where | Origin | Licence |
| --- | --- | --- | --- |
| Vie: character design, Blender models, rig, animations, GLB files, textures, pictures | `assets/vie`, `apps/desktop/src/assets/vie` | Made for Klauvie | [Klauvie asset licence](#klauvie-asset-licence) |
| Companions and effects (dog, cat, bird, heart, stars) | `assets/vie/export`, `apps/desktop/src/assets/vie` | Made for Klauvie | [Klauvie asset licence](#klauvie-asset-licence) |
| Klauvie logo and app icons | `apps/desktop/src/assets/brand`, `apps/desktop/src-tauri/icons`, `apps/desktop/src-tauri/installer` | Drawn for Klauvie | [Klauvie asset licence](#klauvie-asset-licence) |
| Marks for Claude and Codex | `apps/desktop/src/components` | Drawn for Klauvie. They are not the logos of Anthropic or OpenAI, and nothing here gives rights to those companies' names or logos | [Klauvie asset licence](#klauvie-asset-licence) |
| Screenshots | `docs/images` | Klauvie's own interface with made-up data | [Klauvie asset licence](#klauvie-asset-licence) |
| **Vie's voice: 32 recordings** | **Not in this repository**, only in the published installer | Made by the project's owner with ElevenLabs, on a paid plan and with a synthetic voice designed for Vie | [Klauvie asset licence](#klauvie-asset-licence), with the [stricter rules for the voice](#vies-voice) and the terms of ElevenLabs |
| Sound effects | `assets/vie/audio/sfx`, `assets/vie/audio/voice` | Synthesised by a script for Klauvie, without samples. The app does not use them yet | MIT |
| Scripts that build the assets | `assets/vie/build` | Code of Klauvie | MIT |
| DM Sans, JetBrains Mono | npm packages | Their authors | SIL Open Font License 1.1 |
| Lucide icons | npm package | Lucide contributors | ISC |

Packages inside Klauvie and their full licence texts: [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt).

## Klauvie asset licence

Version 1, 26 December 2026. Copyright (c) 2026 the owner of the Klauvie project. All rights that are not given here are reserved.

"The assets" are the items of the table above that point to this section.

**You may**, free of charge:

1. use the assets as part of Klauvie, at home or at work;
2. copy, build and change them together with Klauvie's source code to study it, to run your own copy or to prepare a contribution, also in a public fork that serves this purpose;
3. pass on the official Klauvie installer unchanged;
4. show Klauvie in pictures and videos, for example in a review, a bug report or a talk.

**You may not**, without written permission:

1. use the assets, or something made from them, in another product or service, or as its brand or mascot;
2. sell the assets, or offer them apart from Klauvie, for example as a model, sticker or icon pack;
3. present Vie, the logo or the name Klauvie as your own, or give the impression that your work comes from this project.

If you publish your own product based on Klauvie's code, which the MIT License allows, replace the assets and choose another name.

The assets are provided as they are, without any warranty. The owner is not liable for damage that comes from using them, as far as the law permits this. The permission ends for someone who breaks these rules. What the law allows anyway, such as quotation, stays allowed. This licence claims rights only as far as they exist and belong to the project.

For permission, open an issue in this repository.

*This text was written for this project without a lawyer. It is not legal advice.*

### Copies from before this licence

From 4 December 2026 until the change that added this section, the repository put the files in this table that it contained under the MIT License. **Whoever received a copy under those terms keeps the rights they were given.** The new licence cannot take them back, and does not try to. It applies to the copies distributed with this and later versions, and to everything that is added or changed from now on. The voice recordings of today were never in the repository and never under the MIT License.

## Vie's voice

Vie's voice comes with Klauvie, and you may use it there, as part of the app, free of charge.

The recordings were made with ElevenLabs. Using them is therefore also subject to the ElevenLabs [Terms of Service](https://elevenlabs.io/terms-of-use) and [Prohibited Use Policy](https://elevenlabs.io/use-policy). This page gives no permission that goes beyond those documents.

**You may not:**

1. take the recordings out of Klauvie, or publish, pass on or sell them apart from it;
2. use them to train, fine-tune or improve a voice model or any other AI model, or put them into a dataset;
3. use them to imitate or clone a voice.

The MIT License does not cover the recordings, and they are not in the repository: a build from this source is complete, but silent. How they were made and what is known about their licence: [AUDIO.md](assets/vie/audio/AUDIO.md).

## Names

Klauvie is an independent application and is not affiliated with, endorsed by, or sponsored by Anthropic or OpenAI. Claude and Codex are trademarks of their respective owners.
