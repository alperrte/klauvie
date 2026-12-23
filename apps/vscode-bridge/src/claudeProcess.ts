// Where a Claude conversation runs right now. `claude agents --json` is Claude Code's documented
// list of running sessions for scripts; it asks no model. Each panel conversation is a process
// the window's own extension host started, so its parent tells which window it belongs to, and
// that it is not a terminal session.

import { execFile } from 'node:child_process';
import { join } from 'node:path';

const TIMEOUT_MS = 4_000;
const MAX_OUTPUT = 256 * 1024;

function run(program: string, args: string[]): Promise<string> {
  return new Promise((resolve, reject) => {
    execFile(
      program,
      args,
      { timeout: TIMEOUT_MS, maxBuffer: MAX_OUTPUT, windowsHide: true, encoding: 'utf8' },
      (error, output) => (error ? reject(error) : resolve(output)),
    );
  });
}

/** The process of a running session, or undefined when it does not run. Throws when unclear. */
export function findProcess(output: string, session: string): number | undefined {
  const list: unknown = JSON.parse(output);
  if (!Array.isArray(list)) throw new Error('unexpected list');
  const found = list.filter(
    (entry: unknown) => (entry as { sessionId?: unknown } | null)?.sessionId === session,
  );
  if (found.length === 0) return undefined;
  const pid: unknown = (found[0] as { pid?: unknown }).pid;
  if (found.length > 1 || typeof pid !== 'number' || !Number.isSafeInteger(pid) || pid <= 0) {
    throw new Error('unclear process');
  }
  return pid;
}

async function parentOf(pid: number): Promise<number> {
  const system = process.env.SystemRoot ?? 'C:\\Windows';
  const output = await run(
    join(system, 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe'),
    [
      '-NoProfile',
      '-NonInteractive',
      '-Command',
      `(Get-CimInstance Win32_Process -Filter 'ProcessId=${pid}' -Property ParentProcessId).ParentProcessId`,
    ],
  );
  const parent = Number(output.trim());
  if (!Number.isSafeInteger(parent) || parent <= 0) throw new Error('no parent');
  return parent;
}

export type Place = 'here' | 'elsewhere' | 'notRunning';

/** `extension`: the folder of the installed Claude Code extension. */
export async function placeOf(session: string, extension: string): Promise<Place> {
  const program = join(extension, 'resources', 'native-binary', 'claude.exe');
  const pid = findProcess(await run(program, ['agents', '--json']), session);
  if (pid === undefined) return 'notRunning';
  return (await parentOf(pid)) === process.pid ? 'here' : 'elsewhere';
}
