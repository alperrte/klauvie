import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';

// The module Klauvie adds to Claude Code (crates/klauvie-integrations), run with a stand-in for
// Claude Code. The document it sends is the one `parse_status_line` reads.

const SOURCE = new URL(
  '../../../crates/klauvie-integrations/src/limits_plugin/register.js',
  import.meta.url,
);

interface Window {
  kind: string;
  percentUsed: number;
  resetsAt?: string;
}
interface Measurement {
  changed: string[];
  rateLimits: Window[];
}
type Handler = (
  $: unknown,
  event: Measurement,
  next: (event: Measurement) => unknown,
) => Promise<unknown>;

async function plugin() {
  const source = (await readFile(SOURCE, 'utf8'))
    .replace('__FORWARDER__', '"C:/klauvie-hook.exe"')
    .replace('__CONFIGURATION__', '"cfg"');
  const module = await import(`data:text/javascript,${encodeURIComponent(source)}`);
  const handlers = new Map<string, Handler>();
  module.register((name: string, handler: Handler) => handlers.set(name, handler));
  assert.deepEqual([...handlers.keys()], ['session.measure']);
  return handlers.get('session.measure')!;
}

async function send(event: Measurement, run?: () => Promise<unknown>) {
  const measure = await plugin();
  const calls: { command: string[]; document: unknown }[] = [];
  const $ = {
    process: {
      hookEnv: async () => ({ CLAUDE_CODE_SESSION_ID: 's-1' }),
      run: async (command: string[], { stdin }: { stdin: string }) => {
        calls.push({ command, document: JSON.parse(stdin) });
        return run?.();
      },
    },
  };
  const passedOn = await measure($, event, (same) => same);
  assert.equal(passedOn, event, 'Claude Code always gets its own event back');
  return calls;
}

const FIVE_HOURS = { kind: 'five_hour', percentUsed: 76, resetsAt: '2027-01-15T08:00:00.000Z' };

test('sends the 5-hour and weekly limits to Klauvie and nothing else', async () => {
  const calls = await send({
    changed: ['rateLimits'],
    rateLimits: [
      FIVE_HOURS,
      { kind: 'seven_day', percentUsed: 12.5 },
      { kind: 'something_new', percentUsed: 99 },
    ],
  });
  assert.deepEqual(calls, [
    {
      command: ['C:/klauvie-hook.exe', 'claude-statusline', '--configuration', 'cfg'],
      document: {
        session_id: 's-1',
        rate_limits: {
          five_hour: { used_percentage: 76, resets_at: 1_800_000_000 },
          seven_day: { used_percentage: 12.5, resets_at: null },
        },
      },
    },
  ]);
});

test('sends nothing without limits and never sends old limits as new', async () => {
  assert.deepEqual(await send({ changed: ['cost'], rateLimits: [] }), []);
  assert.deepEqual(await send({ changed: ['context'], rateLimits: [FIVE_HOURS] }), []);
  assert.equal((await send({ changed: ['cost'], rateLimits: [FIVE_HOURS] })).length, 1);
});

test('stays silent when Klauvie is closed or gone', async () => {
  const gone = () => Promise.reject(new Error('ENOENT'));
  assert.equal((await send({ changed: ['cost'], rateLimits: [FIVE_HOURS] }, gone)).length, 1);
});
