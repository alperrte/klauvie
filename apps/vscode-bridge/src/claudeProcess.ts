// The Claude conversations that run right now. `claude agents --json` is Claude Code's documented
// list of running sessions for scripts; it asks no model. Each panel conversation is a process
// the window's own extension host started, so its parent tells which window it belongs to, and
// that it is not a terminal session.

import { execFile } from 'node:child_process';
import { join } from 'node:path';
import { isId } from './protocol.ts';

const TIMEOUT_MS = 4_000;
const MAX_OUTPUT = 256 * 1024;
/** Far longer than a name is no name. Klauvie applies its own rules to the rest. */
const MAX_NAME = 400;

export type RunningSession = {
  session: string;
  /** Undefined when the list does not give a usable process. */
  pid: number | undefined;
  /** Undefined while the conversation only has the name Claude Code makes from its folder. */
  name: string | undefined;
};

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

const comparable = (text: string) => text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '-');

/** Until a conversation has a name, Claude Code calls it `<folder>-<two characters>`. */
function isPlaceholder(name: string, folder: unknown): boolean {
  if (typeof folder !== 'string') return false;
  const last = folder.split(/[\\/]/).findLast((part) => part !== '');
  const start = /^(.+)-[a-z0-9]{2}$/.exec(comparable(name))?.[1];
  return last !== undefined && start === comparable(last);
}

/** Reads the list. Throws when it is not one, so a changed format never looks like no session. */
export function parseSessions(output: string): RunningSession[] {
  const list: unknown = JSON.parse(output);
  if (!Array.isArray(list)) throw new Error('unexpected list');
  return list.flatMap((entry: unknown) => {
    const { sessionId, pid, name, cwd } = (entry ?? {}) as Record<string, unknown>;
    if (!isId(sessionId)) return [];
    const named = typeof name === 'string' && name !== '' && name.length <= MAX_NAME;
    return {
      session: sessionId,
      pid: typeof pid === 'number' && Number.isSafeInteger(pid) && pid > 0 ? pid : undefined,
      name: named && !isPlaceholder(name, cwd) ? name : undefined,
    };
  });
}

/** The process of a running session, or undefined when it does not run. Throws when unclear. */
export function findProcess(list: RunningSession[], session: string): number | undefined {
  const [found, ...others] = list.filter((entry) => entry.session === session);
  if (!found) return undefined;
  if (others.length > 0 || found.pid === undefined) throw new Error('unclear process');
  return found.pid;
}

/** The names of the asked conversations that run and have one. */
export function namesOf(
  list: RunningSession[],
  sessions: string[],
): { session: string; title: string }[] {
  return sessions.flatMap((session) => {
    const title = list.find((entry) => entry.session === session)?.name;
    return title === undefined ? [] : { session, title };
  });
}

/** `extension`: the folder of the installed Claude Code extension. */
export async function runningSessions(extension: string): Promise<RunningSession[]> {
  const program = join(extension, 'resources', 'native-binary', 'claude.exe');
  return parseSessions(await run(program, ['agents', '--json']));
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

export async function placeOf(session: string, extension: string): Promise<Place> {
  const pid = findProcess(await runningSessions(extension), session);
  if (pid === undefined) return 'notRunning';
  return (await parentOf(pid)) === process.pid ? 'here' : 'elsewhere';
}
