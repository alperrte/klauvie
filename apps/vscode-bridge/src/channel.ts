// The folder shared with Klauvie: `windows/` holds one record per open window, `requests/` what
// Klauvie asks and `replies/` what a window answers. Nothing here polls. Windows reports new
// files, and an idle window does no work at all.

import {
  type FSWatcher,
  closeSync,
  fstatSync,
  lstatSync,
  mkdirSync,
  openSync,
  readSync,
  readdirSync,
  renameSync,
  rmSync,
  watch,
  writeFileSync,
} from 'node:fs';
import { dirname, join } from 'node:path';
import {
  MAX_FILE_BYTES,
  MAX_LIFETIME_MS,
  type Reply,
  type RequestFile,
  type WindowRecord,
  isId,
  parseRequestName,
  recordText,
  replyText,
} from './protocol.ts';

const RETRY_MS = 50;
const MAX_RETRIES = 5;

export function channelFolder(environment: NodeJS.ProcessEnv): string | null {
  const local = environment.LOCALAPPDATA;
  return local ? join(local, 'Klauvie', 'bridge') : null;
}

/** The content of a small ordinary file. A link, a folder or a large file is not read. */
export function readSmallFile(path: string): string | null {
  let file: number | undefined;
  try {
    if (!lstatSync(path).isFile()) return null;
    file = openSync(path, 'r');
    if (!fstatSync(file).isFile()) return null;
    const buffer = Buffer.alloc(MAX_FILE_BYTES + 1);
    const length = readSync(file, buffer, 0, buffer.length, 0);
    return length > MAX_FILE_BYTES ? null : buffer.toString('utf8', 0, length);
  } catch {
    return null;
  } finally {
    if (file !== undefined) closeSync(file);
  }
}

/** A junction could lead reads and writes somewhere else. */
function ordinaryFolder(path: string): void {
  if (!lstatSync(path).isDirectory()) throw new Error('unexpected folder');
}

function processRuns(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    // Not allowed to signal it means it exists.
    return (error as NodeJS.ErrnoException).code === 'EPERM';
  }
}

export class Channel {
  readonly #folder: string;
  readonly #window: string;
  #watcher: FSWatcher | undefined;
  #published = '';

  /**
   * Fails while Klauvie's own folder is missing. Klauvie makes that one itself, open to this user
   * only, and does not start in a folder somebody else made.
   */
  constructor(folder: string, window: string) {
    this.#folder = folder;
    this.#window = window;
    ordinaryFolder(dirname(folder));
    for (const path of [
      folder,
      ...['windows', 'requests', 'replies'].map((n) => join(folder, n)),
    ]) {
      try {
        mkdirSync(path);
      } catch (error) {
        if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error;
      }
      ordinaryFolder(path);
    }
  }

  /** Calls `onRequest` for every new request file addressed to this window. */
  listen(onRequest: (file: RequestFile, text: string | null) => void): void {
    let retries = 0;
    let timer: NodeJS.Timeout | undefined;
    const scanIn = (delay: number) => {
      timer ??= setTimeout(scan, delay).unref();
    };
    // Windows drops and merges events in a burst, so an event only says that something changed.
    const scan = () => {
      timer = undefined;
      let busy = false;
      for (const name of this.#names('requests')) {
        const file = parseRequestName(name);
        if (file?.window !== this.#window) continue;
        const path = join(this.#folder, 'requests', name);
        const text = readSmallFile(path);
        try {
          // Removed before anything happens, so one file never acts twice.
          rmSync(path);
        } catch (error) {
          // Not acted on. Another program, such as a virus scanner, may hold it for a moment.
          busy ||= ['EBUSY', 'EPERM'].includes((error as NodeJS.ErrnoException).code ?? '');
          continue;
        }
        onRequest(file, text);
      }
      retries = busy ? retries + 1 : 0;
      if (busy && retries <= MAX_RETRIES) scanIn(RETRY_MS);
    };
    this.#watcher = watch(join(this.#folder, 'requests'), { persistent: false }, () => {
      retries = 0;
      scanIn(0);
    });
    // The folder went away. Without a watcher this window only stops answering.
    this.#watcher.on('error', () => this.#watcher?.close());
  }

  publish(record: WindowRecord): void {
    const text = recordText(record);
    const path = this.#recordPath(this.#window);
    if (text === this.#published && readSmallFile(path) === text) return;
    this.#write(path, text);
    this.#published = text;
  }

  reply(file: RequestFile, reply: Reply): void {
    const name = `${file.request}.${file.window}.${file.kind}.json`;
    this.#write(join(this.#folder, 'replies', name), replyText(file, reply));
  }

  /** Removes the records of windows that ended without doing so, and messages nobody took. */
  sweep(now: number): void {
    for (const name of this.#names('windows')) {
      const id = name.replace(/\.json$/, '');
      if (!isId(id) || id === this.#window) continue;
      const path = this.#recordPath(id);
      let pid: unknown;
      try {
        pid = (JSON.parse(readSmallFile(path) ?? 'null') as { pid?: unknown } | null)?.pid;
      } catch {
        pid = undefined;
      }
      if (typeof pid !== 'number' || !Number.isSafeInteger(pid) || pid <= 0 || !processRuns(pid)) {
        rmSync(path, { force: true });
      }
    }
    for (const folder of ['windows', 'requests', 'replies']) {
      for (const name of this.#names(folder)) {
        if (folder === 'windows' && !name.endsWith('.tmp')) continue;
        const path = join(this.#folder, folder, name);
        try {
          if (now - lstatSync(path).mtimeMs > 2 * MAX_LIFETIME_MS) rmSync(path);
        } catch {
          // Somebody else removed it.
        }
      }
    }
  }

  close(): void {
    this.#watcher?.close();
    rmSync(this.#recordPath(this.#window), { force: true });
  }

  #recordPath(window: string): string {
    return join(this.#folder, 'windows', `${window}.json`);
  }

  #names(folder: string): string[] {
    try {
      return readdirSync(join(this.#folder, folder));
    } catch {
      return [];
    }
  }

  /** The reader sees the whole file or none. */
  #write(path: string, text: string): void {
    const temporary = `${path}.tmp`;
    writeFileSync(temporary, text);
    renameSync(temporary, path);
  }
}
