// The messages between Klauvie and a VS Code window. They travel as small files in a folder only
// this Windows user can write to. Everything read from there is untrusted: a message is taken
// only when every field has the expected shape, and no message can carry a command, a link or a
// path to act on. The most a forged request could do is show an existing conversation.

export const VERSION = 1;
export const MAX_FILE_BYTES = 16 * 1024;
/** No request is valid longer than this, whatever it says. */
export const MAX_LIFETIME_MS = 30_000;
export const MAX_TITLE_SESSIONS = 16;
const MAX_FOLDERS = 16;
const MAX_CODEX_TABS = 32;

const ID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

/** A lower-case UUID: request IDs, window IDs and the conversation IDs of both providers. */
export function isId(value: unknown): value is string {
  return typeof value === 'string' && ID.test(value);
}

export type Provider = 'claude' | 'codex';

export type Ask = { request: string; window: string; expires: number } & (
  { action: 'show'; provider: Provider; session: string } | { action: 'titles'; sessions: string[] }
);

export type Refusal =
  /** The conversation runs somewhere else, such as in a terminal or in another window. */
  | 'elsewhere'
  /** This window's project has no such conversation. Opening it would start an empty one. */
  | 'notFound'
  /** The provider's extension is not available in this window. */
  | 'noExtension'
  /** It could not be found out where the conversation runs. */
  | 'unverified'
  /** The window did not come to the front, so the link could have reached another one. */
  | 'notFocused'
  /** VS Code did not take the link. */
  | 'notOpened';

export type Reply =
  /** `held`: this window's own extension process runs the conversation right now. */
  | { state: 'ready'; held: boolean }
  | { state: 'opened' }
  | { state: 'refused'; reason: Refusal }
  | { state: 'titles'; titles: { session: string; title: string }[] };

export type WindowRecord = {
  window: string;
  pid: number;
  /** `vscode` or `vscode-insiders`. */
  scheme: string;
  workspaceFile: string | null;
  folders: string[];
  providers: Provider[];
  codexTabs: string[];
};

export type RequestFile = { request: string; window: string; kind: 'ask' | 'go' };

export function parseRequestName(name: string): RequestFile | null {
  const [request, window, kind, extension, ...rest] = name.split('.');
  if (rest.length > 0 || extension !== 'json' || (kind !== 'ask' && kind !== 'go')) return null;
  return isId(request) && isId(window) ? { request, window, kind } : null;
}

function parseObject(text: string): Record<string, unknown> | null {
  try {
    const value: unknown = JSON.parse(text);
    return typeof value === 'object' && value !== null && !Array.isArray(value)
      ? (value as Record<string, unknown>)
      : null;
  } catch {
    return null;
  }
}

/** True when the content belongs to the file it was found in. */
function matches(value: Record<string, unknown>, file: RequestFile): boolean {
  return (
    value.version === VERSION && value.request === file.request && value.window === file.window
  );
}

export function parseAsk(text: string, file: RequestFile, now: number): Ask | null {
  const value = parseObject(text);
  if (!value || !matches(value, file)) return null;
  const { expires } = value;
  if (
    typeof expires !== 'number' ||
    !Number.isSafeInteger(expires) ||
    expires <= now ||
    expires > now + MAX_LIFETIME_MS
  ) {
    return null;
  }
  const base = { request: file.request, window: file.window, expires };
  if (value.action === 'show') {
    const { provider, session } = value;
    if ((provider !== 'claude' && provider !== 'codex') || !isId(session)) return null;
    return { ...base, action: 'show', provider, session };
  }
  if (value.action === 'titles') {
    const { sessions } = value;
    if (!Array.isArray(sessions) || sessions.length > MAX_TITLE_SESSIONS) return null;
    return sessions.every(isId) ? { ...base, action: 'titles', sessions } : null;
  }
  return null;
}

export function parseGo(text: string, file: RequestFile): boolean {
  const value = parseObject(text);
  return value !== null && matches(value, file);
}

export function recordText(record: WindowRecord): string {
  return JSON.stringify({
    version: VERSION,
    ...record,
    folders: record.folders.slice(0, MAX_FOLDERS),
    codexTabs: record.codexTabs.filter(isId).slice(0, MAX_CODEX_TABS),
  });
}

export function replyText(file: { request: string; window: string }, reply: Reply): string {
  return JSON.stringify({ version: VERSION, request: file.request, window: file.window, ...reply });
}

/** The conversation a Codex editor tab shows: `openai-codex://route/local/<id>`. */
export function codexTabSession(uri: {
  scheme: string;
  authority: string;
  path: string;
}): string | null {
  if (uri.scheme !== 'openai-codex' || uri.authority !== 'route') return null;
  const [, local, id, ...rest] = uri.path.split('/');
  return local === 'local' && rest.length === 0 && isId(id) ? id : null;
}
