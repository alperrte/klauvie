// Reads the mouth morph tracks of CH_Vie_anim.glb and writes, per clip, the mouth-open envelope at 30 fps.
// The voice lines are timed against it (no phoneme lip-sync: the approved choreography is not changed).
//   node vie_audio_mouth.mjs <out.json>
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const glb = fs.readFileSync(path.join(here, '..', 'export', 'CH_Vie_anim.glb'));
const jl = glb.readUInt32LE(12);
const j = JSON.parse(glb.subarray(20, 20 + jl).toString());
const bin = glb.subarray(20 + jl + 8);

function acc(i) {
  const a = j.accessors[i], v = j.bufferViews[a.bufferView];
  const n = a.count * { SCALAR: 1, VEC3: 3, VEC4: 4 }[a.type];
  const off = (v.byteOffset || 0) + (a.byteOffset || 0);
  return new Float32Array(bin.buffer.slice(bin.byteOffset + off, bin.byteOffset + off + n * 4));
}

const mouthNode = j.nodes.findIndex((n) => n.name === 'CH_Vie_Mouth');
const names = j.meshes[j.nodes[mouthNode].mesh].extras.targetNames;
const idx = (k) => names.indexOf(k);
const OPEN = ['Open', 'RoundO', 'Wide'].map(idx);

const out = {};
for (const a of j.animations) {
  const ch = a.channels.find((c) => c.target.node === mouthNode && c.target.path === 'weights');
  if (!ch) continue;
  const s = a.samplers[ch.sampler];
  const t = acc(s.input), w = acc(s.output), k = names.length;
  const dur = t[t.length - 1];
  const frames = Math.round(dur * 30) + 1;
  const env = [];
  for (let f = 0; f < frames; f++) {
    const tt = f / 30;
    let i = 0;
    while (i < t.length - 2 && t[i + 1] < tt) i++;
    const u = t[i + 1] > t[i] ? Math.min(Math.max((tt - t[i]) / (t[i + 1] - t[i]), 0), 1) : 0;
    let m = 0;
    for (const o of OPEN) m = Math.max(m, w[i * k + o] * (1 - u) + w[(i + 1) * k + o] * u);
    env.push(Math.round(m * 100) / 100);
  }
  const act = env.map((v, f) => (v > 0.15 ? f : -1)).filter((f) => f >= 0);
  out[a.name] = { fps: 30, frames, talk_first_s: act.length ? +(act[0] / 30).toFixed(3) : null, talk_last_s: act.length ? +(act[act.length - 1] / 30).toFixed(3) : null, open: env };
}
fs.writeFileSync(process.argv[2], JSON.stringify(out));
for (const n of ['A01_WakeUp', 'A02_NotificationPull_In', 'A03_Celebration', 'A04_Thinking_In', 'A05_Depleted', 'R01_ReadyToReview', 'I03_HeadPat', 'E10_Tickle'])
  console.log(n.padEnd(26), out[n] ? `talk ${out[n].talk_first_s}-${out[n].talk_last_s}s` : 'no mouth track');
