import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  renameSync,
  rmSync,
  symlinkSync,
  utimesSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { type TestContext, test } from 'node:test';
import { setTimeout as wait } from 'node:timers/promises';
import { Channel } from '../src/channel.ts';
import type { RequestFile, WindowRecord } from '../src/protocol.ts';

function setUp(t: TestContext) {
  const folder = mkdtempSync(join(tmpdir(), 'klauvie-bridge-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const open = () => {
    const window = randomUUID();
    const channel = new Channel(folder, window);
    const got: [RequestFile, string | null][] = [];
    channel.listen((file, text) => got.push([file, text]));
    t.after(() => channel.close());
    return { window, channel, got };
  };
  // As Klauvie writes them: under another name first.
  const put = (name: string, text: string) => {
    const path = join(folder, 'requests', name);
    writeFileSync(`${path}.tmp`, text);
    renameSync(`${path}.tmp`, path);
  };
  return { folder, open, put };
}

async function until(condition: () => boolean) {
  for (let i = 0; i < 100 && !condition(); i++) await wait(20);
  assert.ok(condition());
}

const record = (window: string, pid: number): WindowRecord => ({
  window,
  pid,
  scheme: 'vscode',
  workspaceFile: null,
  folders: ['C:\\work'],
  providers: ['claude'],
  codexTabs: [],
});

test('each window takes only its own requests, exactly once', async (t) => {
  const { folder, open, put } = setUp(t);
  const [a, b] = [open(), open()];
  const names = [a, b].flatMap(({ window }) =>
    Array.from({ length: 10 }, () => `${randomUUID()}.${window}.ask.json`),
  );
  for (const name of names) put(name, '{}');
  put(`${randomUUID()}.${randomUUID()}.ask.json`, '{}');
  await until(() => a.got.length + b.got.length >= 20);
  await wait(100);
  assert.equal(new Set(a.got.map(([file]) => file.request)).size, 10);
  assert.equal(a.got.length, 10);
  assert.equal(b.got.length, 10);
  assert.ok(b.got.every(([file]) => file.window === b.window));
  // The request to a window that does not exist stays for the next sweep.
  assert.equal(readdirSync(join(folder, 'requests')).length, 1);
});

test("Klauvie's own folder is never made here, and a link in its place is refused", (t) => {
  const { folder } = setUp(t);
  const klauvie = join(folder, 'Klauvie');
  assert.throws(() => new Channel(join(klauvie, 'bridge'), randomUUID()));
  assert.ok(!existsSync(klauvie));

  const other = join(folder, 'other');
  mkdirSync(other);
  symlinkSync(other, klauvie, 'junction');
  assert.throws(() => new Channel(join(klauvie, 'bridge'), randomUUID()));
  assert.deepEqual(readdirSync(other), []);

  rmSync(klauvie);
  mkdirSync(klauvie);
  new Channel(join(klauvie, 'bridge'), randomUUID()).close();
  assert.deepEqual(readdirSync(join(klauvie, 'bridge')).sort(), ['replies', 'requests', 'windows']);
});

test('an oversized file and a folder are removed or skipped unread', async (t) => {
  const { folder, open, put } = setUp(t);
  const { window, got } = open();
  mkdirSync(join(folder, 'requests', `${randomUUID()}.${window}.ask.json`));
  put(`${randomUUID()}.${window}.ask.json`, 'x'.repeat(17 * 1024));
  await until(() => got.length > 0);
  await wait(50);
  assert.deepEqual(
    got.map(([, text]) => text),
    [null],
  );
});

test('a link is not followed', async (t) => {
  const { folder, open } = setUp(t);
  const { window, got } = open();
  const secret = join(folder, 'secret.json');
  writeFileSync(secret, '{"secret":true}');
  try {
    symlinkSync(secret, join(folder, 'requests', `${randomUUID()}.${window}.ask.json`));
  } catch {
    return t.skip('links need Developer Mode here');
  }
  await until(() => got.length > 0);
  assert.equal(got[0]?.[1], null);
  assert.ok(existsSync(secret));
});

test('the record of a closed or crashed window disappears, a live one stays', (t) => {
  const { folder, open } = setUp(t);
  const [a, b] = [open(), open()];
  const path = (id: string) => join(folder, 'windows', `${id}.json`);
  a.channel.publish(record(a.window, process.pid));
  b.channel.publish(record(b.window, process.pid));
  const [crashed, broken] = [randomUUID(), randomUUID()];
  // Windows process IDs are multiples of four, so this one never exists.
  writeFileSync(path(crashed), JSON.stringify(record(crashed, 2_147_483_645)));
  writeFileSync(path(broken), '{');
  a.channel.sweep(Date.now());
  assert.deepEqual([crashed, broken].map(path).filter(existsSync), []);
  assert.ok(existsSync(path(b.window)));
  b.channel.close();
  assert.ok(!existsSync(path(b.window)));
  // A record somebody removed comes back with the next change.
  rmSync(path(a.window));
  a.channel.publish(record(a.window, process.pid));
  assert.equal(JSON.parse(readFileSync(path(a.window), 'utf8')).window, a.window);
});

test('messages nobody took are swept after a while', (t) => {
  const { folder, open, put } = setUp(t);
  const { channel } = open();
  const [old, fresh] = [randomUUID(), randomUUID()].map((id) => `${id}.${randomUUID()}.ask.json`);
  for (const name of [old, fresh]) put(name!, '{}');
  const past = new Date(Date.now() - 120_000);
  utimesSync(join(folder, 'requests', old!), past, past);
  channel.sweep(Date.now());
  assert.deepEqual(readdirSync(join(folder, 'requests')), [fresh]);
});
