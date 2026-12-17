// Writes THIRD_PARTY_NOTICES.txt at the repository root: the licence texts of every third-party
// package that ships inside Klauvie. Two sources:
//   - npm: the production dependency tree of apps/desktop (bundled into dist by Vite, which
//     strips licence comments, so the notices must travel separately);
//   - Rust: the normal (not dev, not build) dependency graph of the two shipped binaries,
//     klauvie-desktop and klauvie-hook, for the Windows target, read from `cargo metadata`.
// Licence files are read from the installed packages; nothing is downloaded.
//
//   node scripts/third-party-notices.mjs          write the file
//   node scripts/third-party-notices.mjs --check  exit 1 if the file is missing or stale
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const desktop = fileURLToPath(new URL('..', import.meta.url));
const root = join(desktop, '..', '..');
const out = join(root, 'THIRD_PARTY_NOTICES.txt');
const SHIPPED_BINARIES = ['klauvie-desktop', 'klauvie-hook'];
const TARGET = 'x86_64-pc-windows-msvc';
const LICENCE_FILE = /^(licen[cs]e|copying|notice|unlicense)([-._].*)?$/i;

function licenceTexts(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir, { withFileTypes: true })
    .filter((entry) => entry.isFile() && LICENCE_FILE.test(entry.name))
    .sort((a, b) => a.name.localeCompare(b.name))
    .map((entry) => ({
      file: entry.name,
      text: readFileSync(join(dir, entry.name), 'utf8').replace(/\r\n/g, '\n').trim(),
    }));
}

// ---- npm: production dependencies, resolved like Node does (nearest node_modules first)
function resolvePackage(name, fromDir) {
  let dir = fromDir;
  for (;;) {
    const candidate = join(dir, 'node_modules', name, 'package.json');
    if (existsSync(candidate)) return candidate;
    const parent = dirname(dir);
    if (parent === dir) return null;
    dir = parent;
  }
}

function npmPackages() {
  const manifest = JSON.parse(readFileSync(join(desktop, 'package.json'), 'utf8'));
  const found = new Map();
  const queue = Object.keys(manifest.dependencies ?? {}).map((name) => [name, desktop]);
  while (queue.length > 0) {
    const [name, from] = queue.shift();
    const path = resolvePackage(name, from);
    if (!path) throw new Error(`npm package not installed: ${name} (run npm ci)`);
    const pkg = JSON.parse(readFileSync(path, 'utf8'));
    const key = `${pkg.name}@${pkg.version}`;
    if (found.has(key)) continue;
    const dir = dirname(path);
    found.set(key, {
      name: pkg.name,
      version: pkg.version,
      license: typeof pkg.license === 'string' ? pkg.license : 'see licence text',
      texts: licenceTexts(dir),
    });
    for (const dep of Object.keys(pkg.dependencies ?? {})) queue.push([dep, dir]);
  }
  return [...found.values()];
}

// ---- Rust: normal dependency edges reachable from the shipped binaries
function cargoPackages() {
  const args = ['metadata', '--format-version', '1', '--filter-platform', TARGET, '--locked'];
  let raw;
  try {
    raw = execFileSync('cargo', [...args, '--offline'], { cwd: root, maxBuffer: 1 << 28 });
  } catch {
    raw = execFileSync('cargo', args, { cwd: root, maxBuffer: 1 << 28 });
  }
  const meta = JSON.parse(raw.toString('utf8'));
  const byId = new Map(meta.packages.map((p) => [p.id, p]));
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  const members = new Set(meta.workspace_members);
  const roots = meta.packages.filter((p) => members.has(p.id) && SHIPPED_BINARIES.includes(p.name));
  if (roots.length !== SHIPPED_BINARIES.length)
    throw new Error('shipped binaries not found in metadata');
  const seen = new Set();
  const queue = roots.map((p) => p.id);
  while (queue.length > 0) {
    const id = queue.shift();
    if (seen.has(id)) continue;
    seen.add(id);
    for (const dep of nodes.get(id)?.deps ?? []) {
      if (dep.dep_kinds.some((kind) => kind.kind === null)) queue.push(dep.pkg);
    }
  }
  return [...seen]
    .filter((id) => !members.has(id))
    .map((id) => byId.get(id))
    .map((p) => ({
      name: p.name,
      version: p.version,
      license: p.license ?? (p.license_file ? 'see licence text' : 'unspecified'),
      source: p.repository ?? null,
      texts: licenceTexts(dirname(p.manifest_path)),
    }));
}

// Lists the packages, then prints each distinct licence text once, naming every package that
// ships it. Texts are compared after whitespace is collapsed, so reflowed copies of the same
// licence still group together.
function render(groups) {
  const all = groups.flatMap(([, packages]) => packages);
  const texts = new Map();
  for (const p of all) {
    p.refs = p.texts.map((t) => {
      const key = t.text.replace(/\s+/g, ' ');
      if (!texts.has(key)) texts.set(key, { text: t.text, users: [] });
      const entry = texts.get(key);
      entry.users.push(`${p.name} ${p.version}`);
      return entry;
    });
  }
  const ordered = [...texts.values()].sort(
    (a, b) => b.users.length - a.users.length || a.text.localeCompare(b.text),
  );
  ordered.forEach((entry, index) => (entry.id = index + 1));
  const rule = '='.repeat(78);
  const lines = [];
  for (const [title, packages] of groups) {
    lines.push(rule, title, rule, '');
    const sorted = [...packages].sort(
      (a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version),
    );
    for (const p of sorted) {
      const refs =
        p.refs.length > 0
          ? `texts ${p.refs.map((r) => `#${r.id}`).join(', ')}`
          : `no licence file shipped; full text at ${p.source ?? 'the package source'}`;
      lines.push(`${p.name} ${p.version}  ${p.license}  (${refs})`);
    }
    lines.push('');
  }
  lines.push(rule, `Licence texts (${ordered.length})`, rule, '');
  for (const entry of ordered) {
    lines.push(`--- #${entry.id}, used by: ${entry.users.sort().join(', ')}`, '', entry.text, '');
  }
  return lines.join('\n');
}

const npm = npmPackages();
const cargo = cargoPackages();
const text = [
  'Klauvie third-party notices',
  '',
  'Klauvie includes the open-source packages listed below. Each is used under its own licence,',
  'reproduced here as shipped by the package. Generated by apps/desktop/scripts/third-party-notices.mjs;',
  'do not edit by hand.',
  '',
  'The bundled SQLite library (via libsqlite3-sys) is in the public domain.',
  'The Vie character, its models and its sound effects are original Klauvie assets.',
  '',
  render([
    [`Front end (npm, ${npm.length} packages)`, npm],
    [`Desktop and hook binaries (Rust crates, ${cargo.length} packages)`, cargo],
  ]),
]
  .join('\n')
  .replace(/\n{3,}/g, '\n\n')
  .trimEnd()
  .concat('\n');

if (process.argv.includes('--check')) {
  const current = existsSync(out) ? readFileSync(out, 'utf8').replace(/\r\n/g, '\n') : '';
  if (current !== text) {
    console.error('third-party-notices: THIRD_PARTY_NOTICES.txt is stale; run `npm run notices`.');
    process.exit(1);
  }
  console.log(`third-party-notices: ok (${npm.length} npm, ${cargo.length} crates)`);
} else {
  writeFileSync(out, text);
  const missing = [...npm, ...cargo].filter((p) => p.texts.length === 0).map((p) => p.name);
  console.log(`third-party-notices: wrote ${npm.length} npm and ${cargo.length} crates`);
  if (missing.length > 0) console.log(`without a licence file: ${missing.join(', ')}`);
}
