// Vie's recordings are not in the repository. An installer that speaks gets them from a folder the
// owner names, and only the ones listed in `release_voices.json` by name and SHA-256.
// `npm run check:voices -- <folder>` checks such a folder. With `--write` it lists the recordings
// in the folder as the permitted ones, once each is Opus and belongs to a line of Vie.
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const audio = fileURLToPath(new URL('../../../assets/vie/audio/', import.meta.url));
const PERMITTED = join(audio, 'release_voices.json');
const LANGUAGES = ['tr', 'en'];
const AUDIO = /\.(ogg|opus|mp3|wav|m4a|flac)$/i;

const json = (file) => JSON.parse(readFileSync(file, 'utf8'));
const permitted = () => json(PERMITTED).files;

const hashes = (folder, names) =>
  Object.fromEntries(
    names.sort().map((name) => [
      name,
      createHash('sha256')
        .update(readFileSync(join(folder, name)))
        .digest('hex'),
    ]),
  );

/** Throws unless `folder` holds exactly the permitted files, unchanged. */
export function checkVoices(folder) {
  const expected = permitted();
  const found = hashes(folder, readdirSync(folder));
  const names = new Set([...Object.keys(expected), ...Object.keys(found)]);
  const wrong = [...names].filter((name) => expected[name] !== found[name]);
  if (wrong.length > 0) throw new Error(`missing, changed or not permitted: ${wrong.join(', ')}`);
  return Object.keys(found);
}

/** Throws unless the built front end holds all permitted recordings, or none, and no other audio. */
export function checkBundledVoices(dist, speaks) {
  const assets = join(dist, 'assets');
  const bundled = readdirSync(assets).filter((name) => AUDIO.test(name));
  const found = Object.values(hashes(assets, bundled)).sort();
  const expected = Object.entries(speaks ? permitted() : {})
    .filter(([name]) => AUDIO.test(name))
    .map(([, hash]) => hash)
    .sort();
  if (JSON.stringify(found) !== JSON.stringify(expected))
    throw new Error(
      `the build holds ${found.length} recordings, not the ${expected.length} expected`,
    );
  return found.length;
}

function write(folder) {
  const { lines, target } = json(join(audio, 'voice_lines.json'));
  const names = Object.keys(lines).flatMap((line) =>
    LANGUAGES.map((language) => `vie_${language}_${line}.ogg`),
  );
  for (const name of names) {
    const file = join(folder, name);
    if (!existsSync(file)) throw new Error(`${name} is missing`);
    const bytes = readFileSync(file);
    // The first Ogg page holds the Opus header: its channel count and the rate of the source.
    const header = bytes.indexOf('OpusHead');
    if (
      bytes.toString('latin1', 0, 4) !== 'OggS' ||
      header < 0 ||
      bytes[header + 9] !== 1 ||
      bytes.readUInt32LE(header + 12) !== target.sampleRate
    )
      throw new Error(`${name} is not mono Ogg Opus at ${target.sampleRate} Hz`);
  }
  const files = hashes(folder, [...names, 'voice_envelopes.json']);
  writeFileSync(
    PERMITTED,
    `${JSON.stringify({ comment: "SHA-256 of Vie's recordings that may be part of an installer, and of their mouth data. The files themselves are not in the repository.", files }, null, 2)}\n`,
  );
}

if (process.argv[1] && basename(process.argv[1]) === 'release-voices.mjs') {
  const [folder, option] = process.argv.slice(2);
  try {
    if (!folder) throw new Error('name the folder with the recordings');
    if (option === '--write') write(folder);
    const recordings = checkVoices(folder).filter((name) => extname(name) === '.ogg');
    console.log(`release-voices: ok, ${recordings.length} recordings`);
  } catch (error) {
    console.error(`release-voices: ${error.message}`);
    process.exit(1);
  }
}
