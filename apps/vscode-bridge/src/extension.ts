import { randomUUID } from 'node:crypto';
import * as vscode from 'vscode';
import { Bridge, type ShowAsk } from './bridge.ts';
import { Channel, channelFolder } from './channel.ts';
import { placeOf } from './claudeProcess.ts';
import { type Provider, type Refusal, codexTabSession } from './protocol.ts';

const CLAUDE = 'anthropic.claude-code';
const CODEX = 'openai.chatgpt';
/** Several tabs or folders often change together. One record is written for all of them. */
const PUBLISH_DELAY_MS = 250;

type ClaudeSessions = typeof import('./claudeSessions.ts');
const claudeSessions = (): ClaudeSessions =>
  // A bundle of its own, loaded the first time it is needed.
  require('./claudeSessions.js') as ClaudeSessions;

function localFolders(): string[] {
  return (vscode.workspace.workspaceFolders ?? [])
    .filter((folder) => folder.uri.scheme === 'file')
    .map((folder) => folder.uri.fsPath);
}

function codexTabs(): Map<string, vscode.TabInputCustom> {
  const tabs = new Map<string, vscode.TabInputCustom>();
  for (const { input } of vscode.window.tabGroups.all.flatMap((group) => group.tabs)) {
    if (!(input instanceof vscode.TabInputCustom)) continue;
    const session = codexTabSession(input.uri);
    if (session) tabs.set(session, input);
  }
  return tabs;
}

function providers(): Provider[] {
  const found: Provider[] = [];
  if (vscode.extensions.getExtension(CLAUDE)) found.push('claude');
  if (vscode.extensions.getExtension(CODEX)) found.push('codex');
  return found;
}

async function check(ask: ShowAsk): Promise<{ held: boolean } | Refusal> {
  if (ask.provider === 'codex') {
    // Klauvie has asked Codex itself whether the conversation exists.
    if (!vscode.extensions.getExtension(CODEX)) return 'noExtension';
    return { held: codexTabs().has(ask.session) };
  }
  const extension = vscode.extensions.getExtension(CLAUDE);
  const folder = localFolders()[0];
  if (!extension) return 'noExtension';
  if (!folder) return 'notFound';
  // Claude Code answers a link to an unknown conversation with a new, empty one.
  if (!(await claudeSessions().sessionExists(ask.session, folder))) return 'notFound';
  const place = await placeOf(ask.session, extension.extensionPath);
  return place === 'elsewhere' ? 'elsewhere' : { held: place === 'here' };
}

function focused(limit: number): Promise<boolean> {
  if (vscode.window.state.focused) return Promise.resolve(true);
  return new Promise((resolve) => {
    const finish = (result: boolean) => {
      clearTimeout(timer);
      listener.dispose();
      resolve(result);
    };
    const timer = setTimeout(() => finish(false), limit);
    const listener = vscode.window.onDidChangeWindowState((state) => {
      if (state.focused) finish(true);
    });
  });
}

/** VS Code hands a link of its own scheme to the focused window, which is this one. */
async function open(ask: ShowAsk): Promise<boolean> {
  const tab = ask.provider === 'codex' ? codexTabs().get(ask.session) : undefined;
  if (tab) {
    await vscode.commands.executeCommand('vscode.openWith', tab.uri, tab.viewType);
    return codexTabs().has(ask.session);
  }
  const target =
    ask.provider === 'claude'
      ? { authority: CLAUDE, path: '/open', query: `session=${ask.session}` }
      : { authority: CODEX, path: `/local/${ask.session}` };
  return vscode.env.openExternal(vscode.Uri.from({ scheme: vscode.env.uriScheme, ...target }));
}

async function titles(sessions: string[]): Promise<{ session: string; title: string }[]> {
  const found: { session: string; title: string }[] = [];
  for (const session of sessions) {
    const title = await claudeSessions()
      .sessionTitle(session)
      .catch(() => undefined);
    // Far longer than a name is no name. Klauvie applies its own rules to the rest.
    if (title && title.length <= 400) found.push({ session, title });
  }
  return found;
}

export function activate(context: vscode.ExtensionContext): void {
  const folder = channelFolder(process.env);
  // Only a window on this computer has the conversations Klauvie knows.
  if (process.platform !== 'win32' || !folder || vscode.env.remoteName) return;
  if (start(context, folder)) return;
  // Klauvie has not run on this computer yet. Coming back to the window is a good time to look.
  const retry = vscode.window.onDidChangeWindowState(() => {
    if (start(context, folder)) retry.dispose();
  });
  context.subscriptions.push(retry);
}

function start(context: vscode.ExtensionContext, folder: string): boolean {
  const window = randomUUID();
  let channel: Channel;
  try {
    channel = new Channel(folder, window);
  } catch {
    return false;
  }
  const publish = () =>
    channel.publish({
      window,
      pid: process.pid,
      scheme: vscode.env.uriScheme,
      workspaceFile:
        vscode.workspace.workspaceFile?.scheme === 'file'
          ? vscode.workspace.workspaceFile.fsPath
          : null,
      folders: localFolders(),
      providers: providers(),
      codexTabs: [...codexTabs().keys()],
    });
  let timer: NodeJS.Timeout | undefined;
  const publishSoon = () => {
    clearTimeout(timer);
    timer = setTimeout(publish, PUBLISH_DELAY_MS);
  };

  const bridge = new Bridge({
    now: Date.now,
    reply: (file, reply) => channel.reply(file, reply),
    check,
    focused,
    open,
    titles,
  });
  channel.sweep(Date.now());
  channel.listen((file, text) => {
    if (file.kind === 'ask') channel.sweep(Date.now());
    void bridge.receive(file, text);
  });
  publish();
  context.subscriptions.push(
    vscode.workspace.onDidChangeWorkspaceFolders(publishSoon),
    vscode.extensions.onDidChange(publishSoon),
    vscode.window.tabGroups.onDidChangeTabs(publishSoon),
    vscode.window.onDidChangeWindowState(publishSoon),
    {
      dispose: () => {
        clearTimeout(timer);
        channel.close();
      },
    },
  );
  return true;
}
