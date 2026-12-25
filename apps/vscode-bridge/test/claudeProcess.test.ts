import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { test } from 'node:test';
import { findProcess, namesOf, parseSessions } from '../src/claudeProcess.ts';

const one = randomUUID();
const two = randomUUID();
const list = (...entries: unknown[]) => parseSessions(JSON.stringify(entries));

test('a running conversation has one clear process', () => {
  const sessions = list({ sessionId: one, pid: 42 }, { sessionId: two, pid: 43 });
  assert.equal(findProcess(sessions, two), 43);
  assert.equal(findProcess(sessions, randomUUID()), undefined);
});

test('an unclear process is an error, never a conversation that does not run', () => {
  for (const pid of [undefined, null, 0, -1, 1.5, '42']) {
    assert.throws(() => findProcess(list({ sessionId: one, pid }), one));
  }
  const twice = list({ sessionId: one, pid: 42 }, { sessionId: one, pid: 43 });
  assert.throws(() => findProcess(twice, one));
});

test('an answer that is no list is an error', () => {
  for (const output of ['', 'not json', '{}', 'null', '"text"']) {
    assert.throws(() => parseSessions(output));
  }
});

test('entries without a conversation ID are left out', () => {
  assert.deepEqual(list(null, 7, {}, { sessionId: '../up' }, { sessionId: one, pid: 42 }), [
    { session: one, pid: 42, name: undefined },
  ]);
});

test('only asked conversations are named', () => {
  const sessions = list(
    { sessionId: one, pid: 42, name: 'Fix the login', cwd: 'C:\\work\\shop' },
    { sessionId: two, pid: 43, name: 'Private', cwd: 'C:\\work\\shop' },
  );
  assert.deepEqual(namesOf(sessions, [one, randomUUID()]), [
    { session: one, title: 'Fix the login' },
  ]);
});

test('the name Claude Code makes from the folder is no name', () => {
  const name = (text: unknown, cwd: unknown = 'C:\\work\\My App\\') =>
    list({ sessionId: one, pid: 42, name: text, cwd })[0]?.name;
  assert.equal(name('My App-3f'), undefined);
  assert.equal(name('my-app-3f'), undefined);
  assert.equal(name('my-app-login'), 'my-app-login');
  assert.equal(name('My App'), 'My App');
  assert.equal(name('Fix my app'), 'Fix my app');
  assert.equal(name('my-app-3f', null), 'my-app-3f');
  assert.equal(name('x'.repeat(401)), undefined);
  assert.equal(name(''), undefined);
  assert.equal(name(7), undefined);
});
