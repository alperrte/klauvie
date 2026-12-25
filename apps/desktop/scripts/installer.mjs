// Builds the Windows installer: `npm run installer -- <prerelease|stable> [--voices <folder>]`.
// The release channel is part of the program, so it is named on every build. The forwarder and
// the VS Code extension are built first and put where `tauri.installer.conf.json` and
// `installer/hooks.nsh` expect them.
// Vie's recordings are not in the repository: without `--voices` the installer is silent, with it
// the permitted recordings of that folder are part of this one build (`release-voices.mjs`).
// With the updater's private key, or the path of its file, in `TAURI_SIGNING_PRIVATE_KEY` the
// installer is also signed for installed copies. Its public key is in `tauri.conf.json`.
import { execFileSync, spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { appConfig, checkReleaseFiles, writeReleaseFiles } from './release-files.mjs';
import { checkBundledVoices, checkVoices } from './release-voices.mjs';

const CHANNELS = ['prerelease', 'stable'];
const root = fileURLToPath(new URL('../../..', import.meta.url));
const desktop = join(root, 'apps/desktop');
const tauri = join(desktop, 'src-tauri');
const staged = join(tauri, 'installer/staged');
/** Where the front end looks for recordings when it is built. */
const voiceLocal = join(desktop, 'src/assets/vie/voice-local');

// The compiler writes the paths of its sources into the programs, and with them the Windows
// user name of whoever builds. Cargo separates encoded flags with the unit separator.
process.env.CARGO_ENCODED_RUSTFLAGS = [
  `--remap-path-prefix=${homedir()}=~`,
  `--remap-path-prefix=${root.slice(0, -1)}=klauvie`,
].join('\x1f');

function stop(message) {
  console.error(`installer: ${message}`);
  process.exit(1);
}

function run(command, args, cwd, env = {}) {
  // npm is a script on Windows and needs the shell; every argument here is a constant.
  const { status } = spawnSync(command, args, {
    cwd,
    env: { ...process.env, ...env },
    stdio: 'inherit',
    shell: command === 'npm',
  });
  if (status !== 0) stop(`${command} ${args[0]} failed`);
}

/** The one version of the app, which three files must agree on. */
function version() {
  const json = (file) => JSON.parse(readFileSync(join(desktop, file), 'utf8')).version;
  const cargo = /^version = "(.+)"$/m.exec(readFileSync(join(tauri, 'Cargo.toml'), 'utf8'))?.[1];
  const versions = new Set([json('package.json'), json('src-tauri/tauri.conf.json'), cargo]);
  if (versions.size !== 1) stop(`the versions differ: ${[...versions].join(', ')}`);
  return cargo;
}

const [channel, option, voices] = process.argv.slice(2);
if (!CHANNELS.includes(channel)) stop(`name the release channel: ${CHANNELS.join(' or ')}`);
if (option && (option !== '--voices' || !voices)) stop('the only option is --voices <folder>');
const current = version();
if (current.includes('-') !== (channel === 'prerelease'))
  stop(`version ${current} does not belong to the ${channel} channel`);
const signs = Boolean(process.env.TAURI_SIGNING_PRIVATE_KEY);
if (signs && !appConfig().publicKey)
  stop('tauri.conf.json has no public key for the private key in the environment');
if (existsSync(voiceLocal))
  stop('this checkout holds recordings in voice-local; build an installer from a clean one');

const metadata = execFileSync(
  'cargo',
  ['metadata', '--format-version', '1', '--no-deps', '--locked'],
  { cwd: root, maxBuffer: 64 * 1024 * 1024 },
);
const release = join(JSON.parse(metadata).target_directory, 'release');

rmSync(staged, { recursive: true, force: true });
mkdirSync(staged, { recursive: true });

// Without the C runtime built in, a hook would fail on a computer that has no Visual C++ runtime.
run(
  'cargo',
  // prettier-ignore
  ['rustc', '-p', 'klauvie-hook', '--release', '--locked', '--', '-C', 'target-feature=+crt-static'],
  root,
);
cpSync(join(release, 'klauvie-hook.exe'), join(staged, 'klauvie-hook.exe'));
const bridge = join(root, 'apps/vscode-bridge');
run('npm', ['run', 'build'], bridge);
run(process.execPath, ['scripts/package.mjs', staged], bridge);

// The front end is checked without recordings, because `check:dist` allows none.
run('npm', ['run', 'build'], desktop);
run('npm', ['run', 'check:dist'], desktop);
if (voices) {
  const names = checkVoices(voices);
  process.on('exit', () => rmSync(voiceLocal, { recursive: true, force: true }));
  for (const name of names) cpSync(join(voices, name), join(voiceLocal, name));
}

const bundles = join(release, 'bundle/nsis');
rmSync(bundles, { recursive: true, force: true });
const configs = ['src-tauri/tauri.installer.conf.json'];
if (signs) configs.push('src-tauri/tauri.signed.conf.json');
run(
  'npm',
  ['run', 'tauri', '--', 'build', ...configs.flatMap((file) => ['--config', file])],
  desktop,
  { KLAUVIE_RELEASE_CHANNEL: channel },
);

const recordings = checkBundledVoices(join(desktop, 'dist'), Boolean(voices));
for (const program of [join(staged, 'klauvie-hook.exe'), join(release, 'klauvie-desktop.exe')]) {
  const content = readFileSync(program);
  if (/vcruntime\d+(_\d)?\.dll/i.test(content.toString('latin1')))
    stop(`${program} needs the Visual C++ runtime`);
  if ([homedir(), homedir().replaceAll('\\', '/')].some((home) => content.includes(home)))
    stop(`${program} holds a path of this computer`);
}
writeReleaseFiles(bundles, current);
const { installer, signed } = checkReleaseFiles(bundles, appConfig());
if (signed !== signs) stop('the installer was not signed for updates');
console.log(`${join(bundles, installer)}, ${recordings} recordings`);
if (!signed) console.log('not signed for updates: installed copies cannot install this build');
