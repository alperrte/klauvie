// Checks the production build before it is packaged into the desktop app:
// no dev-only gallery or fixtures, no remote URLs, and no inline script or style (the CSP
// allows only 'self'). Exits non-zero with a list of findings.
//
// The recordings of Vie's voice (src/assets/vie/voice-local, git-ignored) are not under the licence
// of this repository. A build made on a machine that has them embeds them, so any trace of them
// here is a finding. An installer gets the permitted ones on purpose, and only through
// `installer.mjs --voices`, which checks them by their SHA-256.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const dist = fileURLToPath(new URL('../dist', import.meta.url));
const TEXT = /\.(html|js|css|json|svg|txt|map)$/;
// URLs that appear as plain strings inside bundled libraries and are never fetched.
const ALLOWED_URL = [
  /^https?:\/\/www\.w3\.org\//,
  /^https:\/\/react\.dev\/errors\//,
  /^https:\/\/reactjs\.org\/docs\/error-decoder/,
];

function files(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    return statSync(path).isDirectory() ? files(path) : [path];
  });
}

let all;
try {
  all = files(dist);
} catch {
  console.error('check-dist: dist/ not found; run `npm run build` first.');
  process.exit(1);
}

const findings = [];
// Voice line files (vie_<locale>_<event>, see assets/vie/audio/voice_lines.json) and their envelope data.
const VOICE = /vie_(tr|en)_(claude|codex|setup)_|voice-local|voice_envelopes/;
for (const path of all) {
  const name = relative(dist, path);
  if (VOICE.test(name)) findings.push(`${name}: voice recording`);
}
for (const path of all.filter((file) => TEXT.test(file))) {
  const name = relative(dist, path);
  const text = readFileSync(path, 'utf8');
  if (/Gallery|OnboardingLab|fixtures/.test(text))
    findings.push(`${name}: dev page or fixture code`);
  if (/localhost:\d+|127\.0\.0\.1/.test(text)) findings.push(`${name}: dev server address`);
  if (VOICE.test(text)) findings.push(`${name}: reference to a voice recording`);
  for (const [url] of text.matchAll(/https?:\/\/[^\s"'`)<>]+/g)) {
    if (!ALLOWED_URL.some((pattern) => pattern.test(url))) {
      findings.push(`${name}: remote URL ${url}`);
    }
  }
}

// Both windows' pages: the dashboard and the desktop popup.
for (const page of ['index.html', 'popup.html']) {
  let html;
  try {
    html = readFileSync(join(dist, page), 'utf8');
  } catch {
    findings.push(`${page}: missing from the build`);
    continue;
  }
  if (/<script(?![^>]*\bsrc=)[^>]*>/i.test(html)) findings.push(`${page}: inline <script>`);
  if (/<style[\s>]/i.test(html)) findings.push(`${page}: inline <style>`);
  if (/\sstyle=/i.test(html)) findings.push(`${page}: inline style attribute`);
  if (/\son[a-z]+=/i.test(html)) findings.push(`${page}: inline event handler`);
}

if (findings.length > 0) {
  console.error(`check-dist: ${findings.length} finding(s)`);
  for (const finding of findings) console.error(`  - ${finding}`);
  process.exit(1);
}
console.log(`check-dist: ok (${all.length} files)`);
