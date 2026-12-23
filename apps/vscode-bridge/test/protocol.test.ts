import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  MAX_LIFETIME_MS,
  type RequestFile,
  codexTabSession,
  parseAsk,
  parseGo,
  parseRequestName,
  recordText,
} from '../src/protocol.ts';
import { findProcess } from '../src/claudeProcess.ts';

const REQUEST = '11111111-1111-4111-8111-111111111111';
const WINDOW = '22222222-2222-4222-8222-222222222222';
const SESSION = '33333333-3333-4333-8333-333333333333';
const NOW = 1_000_000;
const file: RequestFile = { request: REQUEST, window: WINDOW, kind: 'ask' };
const valid = {
  version: 1,
  request: REQUEST,
  window: WINDOW,
  expires: NOW + 10_000,
  action: 'show',
  provider: 'claude',
  session: SESSION,
};
const ask = (change: object) => parseAsk(JSON.stringify({ ...valid, ...change }), file, NOW);

test('a complete request is accepted and reduced to its known fields', () => {
  assert.deepEqual(ask({ command: 'workbench.action.quit', url: 'https://example.com' }), {
    request: REQUEST,
    window: WINDOW,
    expires: NOW + 10_000,
    action: 'show',
    provider: 'claude',
    session: SESSION,
  });
});

test('a request with a forged or broken field is refused', () => {
  const bad: object[] = [
    { version: 2 },
    { request: SESSION },
    { window: SESSION },
    { expires: NOW },
    { expires: NOW - 1 },
    { expires: NOW + MAX_LIFETIME_MS + 1 },
    { expires: '1010000' },
    { expires: null },
    { action: 'run' },
    { provider: 'other' },
    { session: `${SESSION}&prompt=hello` },
    { session: '../../secret' },
    { session: SESSION.toUpperCase().replace('3', 'A') },
    { session: [SESSION] },
    { action: 'titles', sessions: Array(17).fill(SESSION) },
    { action: 'titles', sessions: ['x'] },
    { action: 'titles', sessions: SESSION },
  ];
  for (const change of bad) assert.equal(ask(change), null, JSON.stringify(change));
  for (const text of ['', '{', 'null', '[]', '1', '"x"']) {
    assert.equal(parseAsk(text, file, NOW), null, text);
  }
});

test('file names are taken literally', () => {
  assert.deepEqual(parseRequestName(`${REQUEST}.${WINDOW}.go.json`), { ...file, kind: 'go' });
  for (const name of [
    `${REQUEST}.${WINDOW}.ask.json.tmp`,
    `${REQUEST}.${WINDOW}.run.json`,
    `${REQUEST}.${WINDOW}.json`,
    `..\\${REQUEST}.${WINDOW}.ask.json`,
    `${REQUEST}.*.ask.json`,
  ]) {
    assert.equal(parseRequestName(name), null, name);
  }
});

test('a confirmation has to name the same request and window', () => {
  const go: RequestFile = { ...file, kind: 'go' };
  assert.equal(parseGo(JSON.stringify(valid), go), true);
  assert.equal(parseGo(JSON.stringify({ ...valid, window: SESSION }), go), false);
  assert.equal(parseGo('{}', go), false);
});

test('only the documented conversation tab of Codex is recognised', () => {
  const tab = (scheme: string, authority: string, path: string) =>
    codexTabSession({ scheme, authority, path });
  assert.equal(tab('openai-codex', 'route', `/local/${SESSION}`), SESSION);
  assert.equal(tab('openai-codex', 'route', `/remote/${SESSION}`), null);
  assert.equal(tab('openai-codex', 'route', `/local/${SESSION}/x`), null);
  assert.equal(tab('file', 'route', `/local/${SESSION}`), null);
});

test('a window record stays bounded', () => {
  const record = JSON.parse(
    recordText({
      window: WINDOW,
      pid: 1,
      scheme: 'vscode',
      workspaceFile: null,
      folders: Array(40).fill('C:\\x'),
      providers: ['claude'],
      codexTabs: ['x', ...Array(40).fill(SESSION)],
    }),
  );
  assert.equal(record.folders.length, 16);
  assert.equal(record.codexTabs.length, 32);
});

test('a running conversation is found only when the list is clear', () => {
  const list = (...entries: object[]) => JSON.stringify(entries);
  assert.equal(findProcess(list({ sessionId: SESSION, pid: 42 }), SESSION), 42);
  assert.equal(findProcess(list({ sessionId: REQUEST, pid: 42 }), SESSION), undefined);
  // The same conversation twice, or a process that is no number: no answer instead of a guess.
  assert.throws(() =>
    findProcess(list({ sessionId: SESSION, pid: 1 }, { sessionId: SESSION, pid: 2 }), SESSION),
  );
  assert.throws(() => findProcess(list({ sessionId: SESSION, pid: '1; calc' }), SESSION));
  assert.throws(() => findProcess('{}', SESSION));
});
