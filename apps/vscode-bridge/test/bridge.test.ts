import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { test } from 'node:test';
import { Bridge, type ShowAsk, type Surroundings } from '../src/bridge.ts';
import type { Reply, RequestFile } from '../src/protocol.ts';

const WINDOW = randomUUID();
const SESSION = randomUUID();

function setUp(change: Partial<Surroundings> = {}) {
  const state = { now: 1_000_000, opened: [] as string[], replies: [] as [string, Reply][] };
  const bridge = new Bridge({
    now: () => state.now,
    reply: (file, reply) => state.replies.push([file.kind, reply]),
    check: () => Promise.resolve({ held: false }),
    focused: () => Promise.resolve(true),
    open: (ask: ShowAsk) => {
      state.opened.push(ask.session);
      return Promise.resolve(true);
    },
    titles: () => Promise.resolve([]),
    ...change,
  });
  const send = (kind: 'ask' | 'go', request: string, content: object = {}) => {
    const file: RequestFile = { request, window: WINDOW, kind };
    const text = JSON.stringify({
      version: 1,
      request,
      window: WINDOW,
      expires: state.now + 10_000,
      action: 'show',
      provider: 'claude',
      session: SESSION,
      ...content,
    });
    return bridge.receive(file, text);
  };
  return { state, send };
}

test('a conversation opens only after the confirmation, and once', async () => {
  const { state, send } = setUp();
  const id = randomUUID();
  await send('ask', id);
  assert.deepEqual(state.opened, []);
  await send('go', id);
  await send('go', id);
  assert.deepEqual(state.opened, [SESSION]);
  assert.deepEqual(state.replies, [
    ['ask', { state: 'ready', held: false }],
    ['go', { state: 'opened' }],
  ]);
});

test('a replayed request is ignored, before and after it was used', async () => {
  const { state, send } = setUp();
  const id = randomUUID();
  await send('ask', id);
  await send('ask', id);
  await send('go', id);
  await send('ask', id);
  await send('go', id);
  assert.equal(state.opened.length, 1);
  assert.equal(state.replies.length, 2);
});

test('a confirmation without a request opens nothing', async () => {
  const { state, send } = setUp();
  await send('go', randomUUID());
  assert.deepEqual([state.opened, state.replies], [[], []]);
});

test('a confirmation that comes too late opens nothing', async () => {
  const { state, send } = setUp();
  const id = randomUUID();
  await send('ask', id);
  state.now += 10_000;
  await send('go', id);
  assert.deepEqual(state.opened, []);
});

test('an expired or unreadable request gets no answer', async () => {
  const { state, send } = setUp();
  await send('ask', randomUUID(), { expires: state.now });
  assert.deepEqual(state.replies, []);
});

test('a conversation this window cannot show is refused and cannot be confirmed', async () => {
  for (const reason of ['elsewhere', 'notRunning', 'noExtension'] as const) {
    const { state, send } = setUp({ check: () => Promise.resolve(reason) });
    const id = randomUUID();
    await send('ask', id);
    await send('go', id);
    assert.deepEqual(state.replies, [['ask', { state: 'refused', reason }]]);
    assert.deepEqual(state.opened, []);
  }
});

test('a failed check proves nothing', async () => {
  const { state, send } = setUp({ check: () => Promise.reject(new Error('timeout')) });
  await send('ask', randomUUID());
  assert.deepEqual(state.replies, [['ask', { state: 'refused', reason: 'unverified' }]]);
});

test('without the focus nothing opens', async () => {
  const { state, send } = setUp({ focused: () => Promise.resolve(false) });
  const id = randomUUID();
  await send('ask', id);
  await send('go', id);
  assert.deepEqual(state.opened, []);
  assert.deepEqual(state.replies[1], ['go', { state: 'refused', reason: 'notFocused' }]);
});

test('two confirmations at the same time open one conversation', async () => {
  let focus: (value: boolean) => void = () => undefined;
  const { state, send } = setUp({
    focused: () => new Promise((resolve) => (focus = resolve)),
  });
  const [first, second] = [randomUUID(), randomUUID()];
  await Promise.all([send('ask', first), send('ask', second)]);
  const running = send('go', first);
  await send('go', second);
  focus(true);
  await running;
  assert.equal(state.opened.length, 1);
  assert.deepEqual(state.replies[2], ['go', { state: 'refused', reason: 'notOpened' }]);
});

test('a flood of requests is cut off', async () => {
  const { state, send } = setUp();
  for (let i = 0; i < 200; i++) await send('ask', randomUUID());
  assert.equal(state.replies.length, 8);
});
