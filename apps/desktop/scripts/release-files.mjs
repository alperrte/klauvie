// The files published next to an installer: when it is signed for the updater, the manifest that
// installed copies read, and the SHA-256 of every file.
// `node scripts/release-files.mjs <folder>` checks the files of a finished build once more before
// they are published; `--write` makes them first, after the installer was signed.
// `node scripts/release-files.mjs --signature <file> <public key file> <version>` checks one signature.
import { createHash, createPublicKey, verify } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';

/** Must match `update_install.rs`, which accepts nothing from anywhere else. */
const DOWNLOADS = 'https://github.com/alperrte/klauvie/releases/download';
const MANIFEST = 'latest.json';
const SUMS = 'SHA256SUMS.txt';
const PLATFORM = 'windows-x86_64';
const config = fileURLToPath(new URL('../src-tauri/tauri.conf.json', import.meta.url));

/** The app's version and the updater's public key; the key is empty until the owner adds one. */
export function appConfig() {
  const { version, plugins } = JSON.parse(readFileSync(config, 'utf8'));
  return { version, publicKey: plugins.updater.pubkey };
}

const sha256 = (file) => createHash('sha256').update(readFileSync(file)).digest('hex');

/** The base64 lines of a minisign key or signature, which Tauri wraps in base64 once more. */
const minisign = (wrapped) =>
  Buffer.from(wrapped, 'base64')
    .toString('utf8')
    .split('\n')
    .map((line) => line.trim());

/** Ed25519 over the file's BLAKE2b hash, and over that signature together with its comment. */
function isSigned(file, signature, publicKey, version) {
  // Two bytes of algorithm and eight of key id come before the key and the signature.
  const key = Buffer.from(minisign(publicKey)[1], 'base64');
  const [, signed, comment, commentSignature] = minisign(signature);
  const packageSignature = Buffer.from(signed, 'base64');
  if (!key.subarray(2, 10).equals(packageSignature.subarray(2, 10))) return false;
  const verifier = createPublicKey({
    key: { kty: 'OKP', crv: 'Ed25519', x: key.subarray(10).toString('base64url') },
    format: 'jwk',
  });
  const trusted = comment.replace(/^trusted comment: /, '');
  const raw = packageSignature.subarray(10);
  return (
    verify(null, createHash('blake2b512').update(readFileSync(file)).digest(), verifier, raw) &&
    verify(
      null,
      Buffer.concat([raw, Buffer.from(trusted)]),
      verifier,
      Buffer.from(commentSignature, 'base64'),
    ) &&
    trusted.split('\t').includes(`version:${version}`)
  );
}

/** Writes them for the one installer in `folder`. */
export function writeReleaseFiles(folder, version) {
  const installer = onlyInstaller(folder);
  const file = join(folder, installer);
  if (existsSync(`${file}.sig`)) {
    const manifest = {
      version,
      platforms: {
        [PLATFORM]: {
          signature: readFileSync(`${file}.sig`, 'utf8').trim(),
          url: `${DOWNLOADS}/v${version}/${installer}`,
        },
      },
    };
    writeFileSync(join(folder, MANIFEST), `${JSON.stringify(manifest, null, 2)}\n`);
  }
  writeFileSync(join(folder, SUMS), sums(folder));
}

/** One line for every published file, as `sha256sum` writes and checks it. */
const sums = (folder) =>
  readdirSync(folder)
    .filter((name) => name !== SUMS)
    .sort()
    .map((name) => `${sha256(join(folder, name))}  ${name}\n`)
    .join('');

function onlyInstaller(folder) {
  const installers = readdirSync(folder).filter((name) => name.endsWith('.exe'));
  if (installers.length !== 1)
    throw new Error(`expected one installer, found ${installers.length}`);
  return installers[0];
}

/** Throws unless every published file belongs to the installer beside it. */
export function checkReleaseFiles(folder, { version, publicKey }) {
  const installer = onlyInstaller(folder);
  const file = join(folder, installer);
  if (!installer.includes(`_${version}_`)) throw new Error(`${installer} is not ${version}`);
  if (readFileSync(join(folder, SUMS), 'utf8') !== sums(folder))
    throw new Error(`${SUMS} does not fit the files beside it`);
  const manifestFile = join(folder, MANIFEST);
  if (!existsSync(manifestFile)) return { installer, signed: false };
  const manifest = JSON.parse(readFileSync(manifestFile, 'utf8'));
  const { signature, url } = manifest.platforms[PLATFORM];
  if (manifest.version !== version || url !== `${DOWNLOADS}/v${version}/${installer}`)
    throw new Error(`${MANIFEST} is not about ${installer}`);
  if (!isSigned(file, signature, publicKey, version))
    throw new Error('the signature does not belong to this installer, version and public key');
  return { installer, signed: true };
}

if (process.argv[1] && basename(process.argv[1]) === 'release-files.mjs') {
  try {
    const [first, ...rest] = process.argv.slice(2);
    if (first === '--signature') {
      const [file, publicKey, version] = rest;
      const text = (path) => readFileSync(path, 'utf8').trim();
      if (!isSigned(file, text(`${file}.sig`), text(publicKey), version))
        throw new Error('the signature does not belong to this file, key and version');
      process.exit(0);
    }
    if (rest[0] === '--write') writeReleaseFiles(first, appConfig().version);
    const { installer, signed } = checkReleaseFiles(first, appConfig());
    console.log(`release-files: ok, ${installer}, ${signed ? 'signed' : 'not signed'} for updates`);
  } catch (error) {
    console.error(`release-files: ${error.message}`);
    process.exit(1);
  }
}
